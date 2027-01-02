//! Modern borderless settings window (1:1 visual & feature parity with CatCursor v1 `SettingsForm.cs`).
//!
//! Design:
//! - Pure Win32 + double-buffered offscreen 32bpp DIB (`CreateCompatibleDC` + `CreateDIBSection`)
//! - Anti-aliased SDF vector rasterizer for cards, shadows, icons, toggles, sliders, and 16 egg badges
//!   (zero emoji tofu boxes across all Windows builds!)
//! - Crisp native `Microsoft YaHei UI` (fallback `Microsoft YaHei`) `CLEARTYPE_QUALITY` text via `DrawTextW`
//! - Same-thread event-driven architecture: `SettingsSnapshot` in, `drain_commands()` out, zero cross-thread locks
//! - Identical software+ClearType pipeline powers `render_to_rgba(tab_index)` for automated PNG visual QA
//! - Zero extra Cargo dependencies (minimal `gdi32` / `user32` / `dwmapi` / `advapi32` FFI declarations)

use core::ffi::c_void;
use core::mem::size_of;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};

use cat_core::persistence::{
    accessory_price, sanitize_cat_name, CatBedLayout, CatBedSkin, CatConfig, DiscoveryLog, EggId,
    FollowMode, NightGlowMode, WeatherMode, DEFAULT_PARTNER_NAME, DEFAULT_PRIMARY_NAME, MAX_SCALE,
    MIN_SCALE, TREAT_STICK_COST,
};
use cat_core::{CatAccessory, CatPersonality, CatSkin};

// =============================================================================
// Logical dimensions & modern studio palette (1:1 with v1 SettingsForm.cs)
// =============================================================================

/// Logical window width at 100% DPI (96 DPI).
pub const WINDOW_LOGICAL_W: f32 = 860.0;
/// Logical window height at 100% DPI (96 DPI).
pub const WINDOW_LOGICAL_H: f32 = 640.0;

const SIDEBAR_W: f32 = 200.0;
const HEADER_H: f32 = 76.0;
const CONTENT_PAD_X: f32 = 26.0;
const CONTENT_RIGHT_RESERVE: f32 = 26.0;
const SCROLL_STEP_PX: f32 = 88.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Color {
    r: u8,
    g: u8,
    b: u8,
    a: u8,
}

impl Color {
    const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// Win32 `COLORREF` (`0x00BBGGRR`).
    const fn to_colorref(self) -> u32 {
        ((self.b as u32) << 16) | ((self.g as u32) << 8) | (self.r as u32)
    }
}

const BG_CANVAS: Color = Color::rgb(246, 247, 249);
const BG_SIDEBAR: Color = Color::rgb(239, 241, 245);
const BORDER_HAIRLINE: Color = Color::rgb(226, 229, 236);
const CARD_BG: Color = Color::rgb(255, 255, 255);
const CARD_BORDER: Color = Color::rgb(229, 232, 239);
const ROW_DIVIDER: Color = Color::rgb(238, 240, 245);
const INK_PRIMARY: Color = Color::rgb(20, 23, 31);
const INK_SECONDARY: Color = Color::rgb(58, 66, 80);
const INK_MUTED: Color = Color::rgb(96, 105, 122);
const ACCENT_INK: Color = Color::rgb(24, 27, 34);
const ACCENT_AMBER: Color = Color::rgb(217, 119, 6);
const ACCENT_AMBER_DARK: Color = Color::rgb(166, 86, 6);
const ACCENT_AMBER_SOFT: Color = Color::rgb(254, 246, 232);
const ACCENT_AMBER_BORDER: Color = Color::rgb(245, 206, 142);
const ACCENT_AMBER_HOVER: Color = Color::rgb(253, 238, 212);
const ACCENT_GREEN: Color = Color::rgb(22, 163, 74);
const ACCENT_GREEN_DARK: Color = Color::rgb(21, 128, 61);
const ACCENT_RED: Color = Color::rgb(220, 38, 38);
const ACCENT_RED_SOFT: Color = Color::rgb(254, 242, 242);
const ACCENT_RED_BORDER: Color = Color::rgb(252, 165, 165);
const ACCENT_RED_HOVER: Color = Color::rgb(254, 226, 226);
const CLOSE_HOVER: Color = Color::rgb(229, 72, 77);
const CLOSE_PRESS: Color = Color::rgb(205, 50, 56);
const SURFACE_SUBTLE: Color = Color::rgb(242, 244, 248);
const SURFACE_HOVER: Color = Color::rgb(233, 236, 242);
const SURFACE_LOCKED: Color = Color::rgb(248, 246, 242);
const BORDER_LOCKED: Color = Color::rgb(234, 224, 210);
const INK_LOCKED: Color = Color::rgb(134, 96, 56);
const WHITE: Color = Color::rgb(255, 255, 255);
const SHADOW_COLOR: Color = Color::rgba(15, 23, 42, 16);
const SHADOW_SOFT: Color = Color::rgba(15, 23, 42, 10);
const ACCENT_ROSE: Color = Color::rgb(225, 84, 128);
const ACCENT_ROSE_SOFT: Color = Color::rgb(255, 241, 245);
const ACCENT_ROSE_BORDER: Color = Color::rgb(252, 214, 226);

/// Quick-pick preset cat nicknames displayed on Tab 0 (subset of `PRESET_CAT_NAMES`).
const QUICK_CAT_NAMES: [&str; 6] = ["旺仔", "十四", "汤圆", "年糕", "煤球", "布丁"];

/// Canonical UI order matching v1 `SettingsForm.cs` (`Aloof`, `Curious`, `Clingy`, `Lazy`, `Chaotic`).
const UI_PERSONALITIES: [CatPersonality; 5] = [
    CatPersonality::Tsundere,
    CatPersonality::Curious,
    CatPersonality::Clingy,
    CatPersonality::Lazy,
    CatPersonality::Playful,
];

const UI_FOLLOW_MODES: [FollowMode; 4] = [
    FollowMode::YarnChase,
    FollowMode::Snappy,
    FollowMode::Chase,
    FollowMode::InstantLock,
];

const UI_WEATHER_MODES: [WeatherMode; 5] = [
    WeatherMode::Off,
    WeatherMode::Auto,
    WeatherMode::Rain,
    WeatherMode::Snow,
    WeatherMode::Firefly,
];

const UI_NIGHT_GLOW_MODES: [NightGlowMode; 3] = [
    NightGlowMode::Auto,
    NightGlowMode::On,
    NightGlowMode::Off,
];

const UI_BED_LAYOUTS: [CatBedLayout; 3] = [
    CatBedLayout::Auto,
    CatBedLayout::Single,
    CatBedLayout::Double,
];

const SCALE_PRESETS: [f32; 4] = [0.62, 0.78, 1.00, 1.25];

// =============================================================================
// Public State & Command Contract (Unidirectional Data Flow)
// =============================================================================

/// Complete read-only UI snapshot synced from the main loop into [`SettingsWindow`].
#[derive(Debug, Clone, PartialEq)]
pub struct SettingsSnapshot {
    pub version_label: String,
    pub is_chinese: bool,
    pub gpu_active: bool,
    pub paused: bool,
    pub in_self_play: bool,
    pub in_corner_shoo: bool,
    pub skin: CatSkin,
    pub partner_skin: Option<CatSkin>,
    pub accessory: CatAccessory,
    pub partner_accessory: CatAccessory,
    pub personality: CatPersonality,
    pub partner_personality: Option<CatPersonality>,
    pub dual_cat_enabled: bool,
    pub scale: f32,
    pub follow_mode: FollowMode,
    pub window_perch_enabled: bool,
    pub shoo_enabled: bool,
    pub fatigue_enabled: bool,
    pub click_through: bool,
    pub sound_muted: bool,
    pub keyboard_enabled: bool,
    pub ime_avoid_enabled: bool,
    pub music_vibe_enabled: bool,
    pub micro_weather_mode: WeatherMode,
    pub night_glow_mode: NightGlowMode,
    pub auto_big_eggs_enabled: bool,
    pub auto_start: bool,
    pub autohide_fullscreen: bool,
    pub show_bones: bool,
    pub fish_count: u32,
    pub unlocked_accessories: HashSet<CatAccessory>,
    pub unlocked_bed_skins: HashSet<CatBedSkin>,
    pub cat_bed_enabled: bool,
    pub cat_bed_skin: CatBedSkin,
    pub cat_bed_layout: CatBedLayout,
    pub discovered_eggs: DiscoveryLog,
    pub treat_active: bool,
    pub laser_active: bool,
    pub yarn_active: bool,
    pub fish_tug_active: bool,
    /// Active editing target on Tab 0 (`0` = primary cat, `1` = partner cat).
    pub editing_slot: usize,
    /// Custom display nickname for the primary cat (defaults to `"旺仔"`).
    pub primary_name: String,
    /// Custom display nickname for the partner cat (defaults to `"十四"`).
    pub partner_name: String,
    /// Local AI Co-Pilot awareness toggle (defaults to `true`).
    pub ai_monitor_enabled: bool,
    /// Automatic daytime sunbeam spot toggle (defaults to `true`).
    pub sunbeam_auto_enabled: bool,
    /// Whether an afternoon sunbeam overlay is currently active on screen.
    pub sunbeam_active: bool,
    /// Whether a Pomodoro focus session is currently active.
    pub focus_active: bool,
    /// Remaining minutes in the active focus session (`0` when idle).
    pub focus_remaining_mins: u32,
    /// Positive companion affection score in `[0.0, 1.0]` (defaults to `0.72`).
    pub mood_affection: f32,
    /// Positive companion comfort score in `[0.0, 1.0]` (defaults to `0.70`).
    pub mood_comfort: f32,
    /// Current local AI work status label (empty displays as `"空闲"` / `"Idle"`).
    pub ai_status_label: String,
}

impl Default for SettingsSnapshot {
    fn default() -> Self {
        Self::from_config(&CatConfig::default())
    }
}

impl SettingsSnapshot {
    /// Initializes a snapshot directly from persistent [`CatConfig`].
    pub fn from_config(cfg: &CatConfig) -> Self {
        Self {
            version_label: "v2.0".to_string(),
            is_chinese: cfg.is_chinese,
            gpu_active: true,
            paused: false,
            in_self_play: false,
            in_corner_shoo: false,
            skin: cfg.skin,
            partner_skin: cfg.partner_skin,
            accessory: cfg.accessory,
            partner_accessory: cfg.partner_accessory,
            personality: cfg.personality,
            partner_personality: cfg.partner_personality,
            dual_cat_enabled: cfg.dual_cat_enabled,
            scale: cfg.scale.clamp(MIN_SCALE, MAX_SCALE),
            follow_mode: cfg.follow_mode,
            window_perch_enabled: cfg.window_perch_enabled,
            shoo_enabled: cfg.shoo_enabled,
            fatigue_enabled: cfg.fatigue_enabled,
            click_through: cfg.click_through,
            sound_muted: cfg.sound_muted,
            keyboard_enabled: cfg.keyboard_enabled,
            ime_avoid_enabled: cfg.ime_avoid_enabled,
            music_vibe_enabled: cfg.music_vibe_enabled,
            micro_weather_mode: cfg.micro_weather_mode,
            night_glow_mode: cfg.night_glow_mode,
            auto_big_eggs_enabled: cfg.auto_big_eggs_enabled,
            auto_start: cfg.auto_start,
            autohide_fullscreen: cfg.autohide_fullscreen,
            show_bones: cfg.show_bones,
            fish_count: cfg.fish_count,
            unlocked_accessories: cfg.unlocked_accessories.clone(),
            unlocked_bed_skins: cfg.unlocked_bed_skins.clone(),
            cat_bed_enabled: cfg.cat_bed_enabled,
            cat_bed_skin: cfg.cat_bed_skin,
            cat_bed_layout: cfg.cat_bed_layout,
            discovered_eggs: cfg.discovered_eggs,
            treat_active: false,
            laser_active: false,
            yarn_active: false,
            fish_tug_active: false,
            editing_slot: 0,
            primary_name: sanitize_cat_name(&cfg.primary_name, DEFAULT_PRIMARY_NAME),
            partner_name: sanitize_cat_name(&cfg.partner_name, DEFAULT_PARTNER_NAME),
            ai_monitor_enabled: cfg.ai_monitor_enabled,
            sunbeam_auto_enabled: cfg.sunbeam_auto_enabled,
            sunbeam_active: false,
            focus_active: false,
            focus_remaining_mins: 0,
            mood_affection: 0.72,
            mood_comfort: 0.70,
            ai_status_label: String::new(),
        }
    }

    fn display_name_for_slot(&self, slot: usize) -> String {
        if slot == 1 {
            sanitize_cat_name(&self.partner_name, DEFAULT_PARTNER_NAME)
        } else {
            sanitize_cat_name(&self.primary_name, DEFAULT_PRIMARY_NAME)
        }
    }

    fn is_accessory_unlocked(&self, acc: CatAccessory) -> bool {
        accessory_price(acc) == 0 || self.unlocked_accessories.contains(&acc)
    }

    fn is_bed_skin_unlocked(&self, skin: CatBedSkin) -> bool {
        skin.price() == 0 || self.unlocked_bed_skins.contains(&skin)
    }

    fn effective_editing_slot(&self) -> usize {
        if self.dual_cat_enabled && self.editing_slot == 1 {
            1
        } else {
            0
        }
    }

    fn effective_partner_skin(&self) -> CatSkin {
        self.partner_skin.unwrap_or(match self.skin {
            CatSkin::Siamese => CatSkin::SmokyTabby,
            CatSkin::SmokyTabby => CatSkin::Siamese,
        })
    }

    fn active_skin_for_slot(&self, slot: usize) -> CatSkin {
        if slot == 1 {
            self.effective_partner_skin()
        } else {
            self.skin
        }
    }

    fn active_accessory_for_slot(&self, slot: usize) -> CatAccessory {
        if slot == 1 {
            self.partner_accessory
        } else {
            self.accessory
        }
    }

    fn t<'a>(&self, zh: &'a str, en: &'a str) -> &'a str {
        if self.is_chinese {
            zh
        } else {
            en
        }
    }
}

/// User actions emitted by [`SettingsWindow`] to be applied by the main loop.
#[derive(Debug, Clone, PartialEq)]
pub enum SettingsCommand {
    TogglePause,
    ToggleStandbyOrShoo,
    SetEditingSlot(usize),
    SetCatName {
        slot: usize,
        name: String,
    },
    SelectSkin {
        slot: usize,
        skin: CatSkin,
    },
    SetPartnerSkinOverride(Option<CatSkin>),
    SelectAccessory {
        slot: usize,
        accessory: CatAccessory,
    },
    SetPersonality {
        slot: usize,
        personality: CatPersonality,
    },
    SetPartnerPersonalityAuto,
    SetDualCatEnabled(bool),
    SetScale {
        scale: f32,
        commit: bool,
    },
    SetFollowMode(FollowMode),
    SetWindowPerchEnabled(bool),
    SetShooEnabled(bool),
    SetFatigueEnabled(bool),
    SetClickThrough(bool),
    SetSoundMuted(bool),
    SetKeyboardEnabled(bool),
    SetImeAvoidEnabled(bool),
    SetMusicVibeEnabled(bool),
    SetWeatherMode(WeatherMode),
    SetNightGlowMode(NightGlowMode),
    SetAutoBigEggsEnabled(bool),
    SetAutoStart(bool),
    SetAutoHideFullscreen(bool),
    SetShowBones(bool),
    SetLanguageChinese(bool),
    SetCatBedEnabled(bool),
    SelectCatBedSkin(CatBedSkin),
    SetCatBedLayout(CatBedLayout),
    ToggleTreatStick,
    ToggleLaserPointer,
    ToggleYarnBall,
    ToggleFishTug,
    ToggleAiMonitor(bool),
    ToggleSunbeamAuto(bool),
    ToggleSunbeamNow,
    StartFocus(u32),
    StopFocus,
    PreviewAiStatus(u8),
    CheckUpdate,
    OpenCustomSkinFolder,
    OpenLogFile,
}

// =============================================================================
// Minimal Win32 FFI (0 extra Cargo dependencies)
// =============================================================================

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct WinRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
#[allow(dead_code)]
struct MonitorInfo {
    cb_size: u32,
    rc_monitor: WinRect,
    rc_work: WinRect,
    dw_flags: u32,
}

#[repr(C)]
#[allow(dead_code)]
struct PaintStruct {
    hdc: isize,
    f_erase: i32,
    rc_paint: WinRect,
    f_restore: i32,
    f_inc_update: i32,
    rgb_reserved: [u8; 32],
}

impl Default for PaintStruct {
    fn default() -> Self {
        Self {
            hdc: 0,
            f_erase: 0,
            rc_paint: WinRect::default(),
            f_restore: 0,
            f_inc_update: 0,
            rgb_reserved: [0; 32],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
#[allow(dead_code)]
struct BitmapInfoHeader {
    bi_size: u32,
    bi_width: i32,
    bi_height: i32,
    bi_planes: u16,
    bi_bit_count: u16,
    bi_compression: u32,
    bi_size_image: u32,
    bi_x_pels_per_meter: i32,
    bi_y_pels_per_meter: i32,
    bi_clr_used: u32,
    bi_clr_important: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
#[allow(dead_code)]
struct RgbQuad {
    rgb_blue: u8,
    rgb_green: u8,
    rgb_red: u8,
    rgb_reserved: u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
#[allow(dead_code)]
struct BitmapInfo {
    bmi_header: BitmapInfoHeader,
    bmi_colors: [RgbQuad; 1],
}

#[repr(C)]
#[derive(Clone, Copy)]
#[allow(dead_code)]
struct LogFontW {
    lf_height: i32,
    lf_width: i32,
    lf_escapement: i32,
    lf_orientation: i32,
    lf_weight: i32,
    lf_italic: u8,
    lf_underline: u8,
    lf_strike_out: u8,
    lf_char_set: u8,
    lf_out_precision: u8,
    lf_clip_precision: u8,
    lf_quality: u8,
    lf_pitch_and_family: u8,
    lf_face_name: [u16; 32],
}

#[repr(C)]
#[allow(dead_code)]
struct TrackMouseEventData {
    cb_size: u32,
    dw_flags: u32,
    hwnd_track: isize,
    dw_hover_time: u32,
}

#[repr(C)]
#[allow(dead_code)]
struct WndClassExW {
    cb_size: u32,
    style: u32,
    lpfn_wnd_proc: Option<unsafe extern "system" fn(isize, u32, usize, isize) -> isize>,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: isize,
    h_icon: isize,
    h_cursor: isize,
    hbr_background: isize,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
    h_icon_sm: isize,
}

const BI_RGB: u32 = 0;
const DIB_RGB_COLORS: u32 = 0;
const SRCCOPY: u32 = 0x00CC_0020;
const TRANSPARENT_BK: i32 = 1;
const DEFAULT_CHARSET: u8 = 1;
const CLEARTYPE_QUALITY: u8 = 5;
const FW_NORMAL: i32 = 400;
const FW_BOLD: i32 = 700;

const DT_LEFT: u32 = 0x0000_0000;
const DT_CENTER: u32 = 0x0000_0001;
const DT_RIGHT: u32 = 0x0000_0002;
const DT_VCENTER: u32 = 0x0000_0004;
const DT_SINGLELINE: u32 = 0x0000_0020;
const DT_NOPREFIX: u32 = 0x0000_0800;
const DT_END_ELLIPSIS: u32 = 0x0000_8000;

const CS_DROPSHADOW: u32 = 0x0002_0000;
const WS_POPUP: u32 = 0x8000_0000;
const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_CAPTION: u32 = 0x00C0_0000;
const WS_BORDER: u32 = 0x0080_0000;
const WS_TABSTOP: u32 = 0x0001_0000;
const WS_MINIMIZEBOX: u32 = 0x0002_0000;
const WS_SYSMENU: u32 = 0x0008_0000;
const WS_EX_DLGMODALFRAME: u32 = 0x0000_0001;
const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;
const WS_EX_APPWINDOW: u32 = 0x0004_0000;
const ES_AUTOHSCROLL: u32 = 0x0080;
const BS_PUSHBUTTON: u32 = 0x0000;
const BS_DEFPUSHBUTTON: u32 = 0x0001;
const SS_LEFT: u32 = 0x0000;
const COLOR_BTNFACE_BRUSH: isize = 16; // COLOR_BTNFACE + 1

const SW_HIDE: i32 = 0;
const SW_SHOWNORMAL: i32 = 1;
const SW_MINIMIZE: i32 = 6;
const SW_RESTORE: i32 = 9;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const SIZE_MINIMIZED: usize = 1;
const SM_CXSCREEN: i32 = 0;
const SM_CYSCREEN: i32 = 1;
const MONITOR_DEFAULTTONEAREST: u32 = 2;

const WM_DESTROY: u32 = 0x0002;
const WM_SIZE: u32 = 0x0005;
const WM_PAINT: u32 = 0x000F;
const WM_CLOSE: u32 = 0x0010;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_SETCURSOR: u32 = 0x0020;
const WM_SETFONT: u32 = 0x0030;
const WM_SETICON: u32 = 0x0080;
const WM_NCHITTEST: u32 = 0x0084;
const WM_NCLBUTTONDOWN: u32 = 0x00A1;
const WM_COMMAND: u32 = 0x0111;
const EM_SETSEL: u32 = 0x00B1;
const EM_SETLIMITTEXT: u32 = 0x00C5;
const IDOK: usize = 1;
const IDCANCEL: usize = 2;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_MOUSEWHEEL: u32 = 0x020A;
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_CAPTURECHANGED: u32 = 0x0215;
const WM_DPICHANGED: u32 = 0x02E0;

const ICON_SMALL: usize = 0;
const ICON_BIG: usize = 1;
const HTCLIENT: isize = 1;
const HTCAPTION: usize = 2;
const TME_LEAVE: u32 = 0x0000_0002;

const IDC_ARROW_ID: usize = 32512;
const IDC_HAND_ID: usize = 32649;

const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWCP_ROUND: u32 = 2;
const DWMWA_BORDER_COLOR: u32 = 34;

const HKEY_CURRENT_USER: isize = (0x8000_0001u32 as i32) as isize;
const KEY_READ: u32 = 0x0002_0019;
const KEY_WRITE: u32 = 0x0002_0006;
const REG_SZ: u32 = 1;
const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE_NAME: &str = "CatCursor";

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(lp_module_name: *const u16) -> isize;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(hdc: isize) -> isize;
    fn DeleteDC(hdc: isize) -> i32;
    fn CreateDIBSection(
        hdc: isize,
        pbmi: *const BitmapInfo,
        usage: u32,
        ppv_bits: *mut *mut c_void,
        h_section: isize,
        offset: u32,
    ) -> isize;
    fn SelectObject(hdc: isize, h: isize) -> isize;
    fn DeleteObject(ho: isize) -> i32;
    fn BitBlt(
        hdc: isize,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        hdc_src: isize,
        x1: i32,
        y1: i32,
        rop: u32,
    ) -> i32;
    fn CreateFontIndirectW(lplf: *const LogFontW) -> isize;
    fn SetBkMode(hdc: isize, mode: i32) -> i32;
    fn SetTextColor(hdc: isize, color: u32) -> u32;
    fn GetTextFaceW(hdc: isize, c: i32, lp_name: *mut u16) -> i32;
    fn SaveDC(hdc: isize) -> i32;
    fn RestoreDC(hdc: isize, n_saved_dc: i32) -> i32;
    fn IntersectClipRect(hdc: isize, left: i32, top: i32, right: i32, bottom: i32) -> i32;
    fn GdiFlush() -> i32;
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassExW(lpwcx: *const WndClassExW) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class_name: *const u16,
        window_name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: isize,
        menu: isize,
        instance: isize,
        param: *mut c_void,
    ) -> isize;
    fn DestroyWindow(hwnd: isize) -> i32;
    fn DefWindowProcW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn ShowWindow(hwnd: isize, cmd_show: i32) -> i32;
    fn IsIconic(hwnd: isize) -> i32;
    fn IsWindowVisible(hwnd: isize) -> i32;
    fn SetForegroundWindow(hwnd: isize) -> i32;
    fn SetWindowPos(
        hwnd: isize,
        insert_after: isize,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
    fn GetClientRect(hwnd: isize, rect: *mut WinRect) -> i32;
    fn GetDpiForWindow(hwnd: isize) -> u32;
    fn GetSystemMetrics(index: i32) -> i32;
    fn MonitorFromWindow(hwnd: isize, dw_flags: u32) -> isize;
    fn GetMonitorInfoW(hmonitor: isize, lpmi: *mut MonitorInfo) -> i32;
    fn GetDC(hwnd: isize) -> isize;
    fn ReleaseDC(hwnd: isize, hdc: isize) -> i32;
    fn BeginPaint(hwnd: isize, ps: *mut PaintStruct) -> isize;
    fn EndPaint(hwnd: isize, ps: *const PaintStruct) -> i32;
    fn InvalidateRect(hwnd: isize, rect: *const WinRect, erase: i32) -> i32;
    fn DrawTextW(
        hdc: isize,
        text: *const u16,
        cch_text: i32,
        lprc: *mut WinRect,
        format: u32,
    ) -> i32;
    fn TrackMouseEvent(event_track: *mut TrackMouseEventData) -> i32;
    fn LoadCursorW(instance: isize, name: *const u16) -> isize;
    fn SetCursor(hcursor: isize) -> isize;
    fn GetCapture() -> isize;
    fn SetCapture(hwnd: isize) -> isize;
    fn ReleaseCapture() -> i32;
    fn SendMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn ScreenToClient(hwnd: isize, pt: *mut WinPoint) -> i32;
    fn ClientToScreen(hwnd: isize, pt: *mut WinPoint) -> i32;
    fn DestroyIcon(hicon: isize) -> i32;
    fn EnableWindow(hwnd: isize, enable: i32) -> i32;
    fn GetWindowRect(hwnd: isize, rect: *mut WinRect) -> i32;
    fn GetWindowTextW(hwnd: isize, lp_string: *mut u16, n_max_count: i32) -> i32;
    fn SetFocus(hwnd: isize) -> isize;
    fn IsWindow(hwnd: isize) -> i32;
    fn GetMessageW(
        lp_msg: *mut WinMsg,
        hwnd: isize,
        w_msg_filter_min: u32,
        w_msg_filter_max: u32,
    ) -> i32;
    fn TranslateMessage(lp_msg: *const WinMsg) -> i32;
    fn DispatchMessageW(lp_msg: *const WinMsg) -> isize;
    fn IsDialogMessageW(h_dlg: isize, lp_msg: *const WinMsg) -> i32;
    fn PostQuitMessage(n_exit_code: i32);
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct WinPoint {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct WinMsg {
    hwnd: isize,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    pt: WinPoint,
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: isize,
        dw_attribute: u32,
        pv_attribute: *const c_void,
        cb_attribute: u32,
    ) -> i32;
}

#[link(name = "advapi32")]
extern "system" {
    fn RegOpenKeyExW(
        hkey: isize,
        sub_key: *const u16,
        options: u32,
        sam_desired: u32,
        phk_result: *mut isize,
    ) -> i32;
    fn RegCreateKeyExW(
        hkey: isize,
        sub_key: *const u16,
        reserved: u32,
        lp_class: *const u16,
        options: u32,
        sam_desired: u32,
        security_attributes: *const c_void,
        phk_result: *mut isize,
        disposition: *mut u32,
    ) -> i32;
    fn RegQueryValueExW(
        hkey: isize,
        value_name: *const u16,
        reserved: *mut u32,
        lp_type: *mut u32,
        lp_data: *mut u8,
        lpcb_data: *mut u32,
    ) -> i32;
    fn RegSetValueExW(
        hkey: isize,
        value_name: *const u16,
        reserved: u32,
        dw_type: u32,
        lp_data: *const u8,
        cb_data: u32,
    ) -> i32;
    fn RegDeleteValueW(hkey: isize, value_name: *const u16) -> i32;
    fn RegCloseKey(hkey: isize) -> i32;
}

fn wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(core::iter::once(0)).collect()
}

#[inline]
fn lparam_x(lp: isize) -> i32 {
    (lp & 0xFFFF) as u16 as i16 as i32
}

#[inline]
fn lparam_y(lp: isize) -> i32 {
    ((lp >> 16) & 0xFFFF) as u16 as i16 as i32
}

// =============================================================================
// High-DPI Monitor Work-Area Clamping & Windows Startup Registry Helper
// =============================================================================

fn query_monitor_work_area(hwnd: isize) -> WinRect {
    let hmon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    if hmon != 0 {
        let mut mi = MonitorInfo {
            cb_size: size_of::<MonitorInfo>() as u32,
            ..MonitorInfo::default()
        };
        if unsafe { GetMonitorInfoW(hmon, &mut mi) } != 0
            && mi.rc_work.right > mi.rc_work.left
            && mi.rc_work.bottom > mi.rc_work.top
        {
            return mi.rc_work;
        }
    }
    let sw = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(800);
    let sh = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(600);
    WinRect {
        left: 0,
        top: 0,
        right: sw,
        bottom: sh,
    }
}

/// Computes physical window `(width, height)` for `dpi_scale`, clamped within
/// `(work_w - 24).max(480)` × `(work_h - 24).max(380)` so 150%/200% DPI screens
/// never overflow behind the taskbar.
fn clamp_window_size_to_work_area(dpi_scale: f32, work_w: i32, work_h: i32) -> (i32, i32) {
    let scale = dpi_scale.clamp(1.0, 2.5);
    let desired_w = (WINDOW_LOGICAL_W * scale).round() as i32;
    let desired_h = (WINDOW_LOGICAL_H * scale).round() as i32;
    let max_w = (work_w - 24).max(480);
    let max_h = (work_h - 24).max(380);
    (desired_w.min(max_w).max(480), desired_h.min(max_h).max(380))
}

fn normalize_windows_path(path: &str) -> String {
    let s = path.trim();
    let s = s.strip_prefix(r"\\?\").unwrap_or(s);
    s.replace('/', "\\").to_lowercase()
}

fn extract_exe_from_run_value(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix('"') {
        if let Some(end) = rest.find('"') {
            return &rest[..end];
        }
        return rest.trim_end_matches('"');
    }
    trimmed.trim_matches('"')
}

fn registry_value_matches_exe(reg_value: &str, current_exe: &std::path::Path) -> bool {
    let reg_exe = extract_exe_from_run_value(reg_value);
    if reg_exe.is_empty() {
        return false;
    }
    let reg_path = std::path::Path::new(reg_exe);
    if let (Ok(a), Ok(b)) = (std::fs::canonicalize(reg_path), std::fs::canonicalize(current_exe)) {
        return normalize_windows_path(&a.to_string_lossy())
            == normalize_windows_path(&b.to_string_lossy());
    }
    normalize_windows_path(reg_exe) == normalize_windows_path(&current_exe.to_string_lossy())
}

/// Checks whether `HKCU\...\Run\CatCursor` is registered AND points to the current executable.
/// Avoids false positives when an older v1 binary path is still present in the registry.
pub fn is_auto_start_enabled() -> bool {
    let Ok(current_exe) = std::env::current_exe() else {
        return false;
    };
    let subkey = wide_z(RUN_SUBKEY);
    let val_name = wide_z(RUN_VALUE_NAME);
    let mut hkey: isize = 0;
    let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) };
    if status != 0 || hkey == 0 {
        return false;
    }
    let mut ty: u32 = 0;
    let mut len: u32 = 0;
    let q = unsafe {
        RegQueryValueExW(
            hkey,
            val_name.as_ptr(),
            core::ptr::null_mut(),
            &mut ty,
            core::ptr::null_mut(),
            &mut len,
        )
    };
    if q != 0 || ty != REG_SZ || len < 2 || len > 65_536 {
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        return false;
    }
    let mut wide_buf = vec![0u16; (len as usize + 1) / 2];
    let mut byte_len = (wide_buf.len() * 2) as u32;
    let q2 = unsafe {
        RegQueryValueExW(
            hkey,
            val_name.as_ptr(),
            core::ptr::null_mut(),
            &mut ty,
            wide_buf.as_mut_ptr() as *mut u8,
            &mut byte_len,
        )
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if q2 != 0 || ty != REG_SZ {
        return false;
    }
    let u16_count = (byte_len as usize / 2).min(wide_buf.len());
    wide_buf.truncate(u16_count);
    while wide_buf.last() == Some(&0) {
        wide_buf.pop();
    }
    let reg_str = String::from_utf16_lossy(&wide_buf);
    registry_value_matches_exe(&reg_str, &current_exe)
}

/// Writes or removes the `CatCursor` entry under `HKCU\...\Run`.
/// When `enabled == false`, removes the value cleanly with zero registry residue.
pub fn set_auto_start_enabled(enabled: bool) -> Result<(), String> {
    let subkey = wide_z(RUN_SUBKEY);
    let val_name = wide_z(RUN_VALUE_NAME);
    let mut hkey: isize = 0;
    let mut disp: u32 = 0;
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            core::ptr::null(),
            0,
            KEY_WRITE,
            core::ptr::null(),
            &mut hkey,
            &mut disp,
        )
    };
    if status != 0 || hkey == 0 {
        return Err(format!("RegCreateKeyExW failed: {}", status));
    }

    let result = if enabled {
        match std::env::current_exe() {
            Ok(exe) => {
                let cmd = format!("\"{}\"", exe.display());
                let wide = wide_z(&cmd);
                let bytes_len = (wide.len() * 2) as u32;
                let s = unsafe {
                    RegSetValueExW(
                        hkey,
                        val_name.as_ptr(),
                        0,
                        REG_SZ,
                        wide.as_ptr() as *const u8,
                        bytes_len,
                    )
                };
                if s == 0 {
                    Ok(())
                } else {
                    Err(format!("RegSetValueExW failed: {}", s))
                }
            }
            Err(e) => Err(format!("current_exe failed: {}", e)),
        }
    } else {
        let s = unsafe { RegDeleteValueW(hkey, val_name.as_ptr()) };
        // ERROR_FILE_NOT_FOUND (2) is fine when disabling an absent key.
        if s == 0 || s == 2 {
            Ok(())
        } else {
            Err(format!("RegDeleteValueW failed: {}", s))
        }
    };

    unsafe {
        let _ = RegCloseKey(hkey);
    }
    result
}

// =============================================================================
// RAII GDI Resources (Fonts + Top-Down 32bpp DIB Backbuffer)
// =============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FontKind {
    PageTitle,
    Brand,
    SectionTitle,
    BodyBold,
    Body,
    CaptionBold,
    Caption,
    Badge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TextAlignH {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TextAlignV {
    Center,
}

struct FontSet {
    dpi: f32,
    handles: [isize; 8],
}

impl FontSet {
    fn index(kind: FontKind) -> usize {
        kind as usize
    }

    fn create(hdc: isize, dpi: f32) -> Self {
        let family = resolve_ui_font_family(hdc);
        let px = |pt: f32| -> i32 { -((pt * 96.0 / 72.0) * dpi).round().max(9.0) as i32 };
        let specs: [(f32, i32); 8] = [
            (13.5, FW_BOLD),   // PageTitle
            (11.0, FW_BOLD),   // Brand
            (9.5, FW_BOLD),    // SectionTitle
            (9.0, FW_BOLD),    // BodyBold
            (9.0, FW_NORMAL),  // Body
            (8.5, FW_BOLD),    // CaptionBold
            (8.5, FW_NORMAL),  // Caption
            (8.0, FW_BOLD),    // Badge
        ];
        let mut handles = [0isize; 8];
        for (i, (pt, weight)) in specs.iter().enumerate() {
            handles[i] = create_cleartype_font(&family, px(*pt), *weight);
        }
        Self { dpi, handles }
    }

    fn get(&self, kind: FontKind) -> isize {
        self.handles[Self::index(kind)]
    }
}

impl Drop for FontSet {
    fn drop(&mut self) {
        for h in &mut self.handles {
            if *h != 0 {
                unsafe {
                    let _ = DeleteObject(*h);
                }
                *h = 0;
            }
        }
    }
}

fn fill_face_name(buf: &mut [u16; 32], name: &str) {
    buf.fill(0);
    for (i, u) in name.encode_utf16().take(31).enumerate() {
        buf[i] = u;
    }
}

fn create_cleartype_font(family: &str, height_px: i32, weight: i32) -> isize {
    let mut lf = LogFontW {
        lf_height: height_px,
        lf_width: 0,
        lf_escapement: 0,
        lf_orientation: 0,
        lf_weight: weight,
        lf_italic: 0,
        lf_underline: 0,
        lf_strike_out: 0,
        lf_char_set: DEFAULT_CHARSET,
        lf_out_precision: 0,
        lf_clip_precision: 0,
        lf_quality: CLEARTYPE_QUALITY,
        lf_pitch_and_family: 0,
        lf_face_name: [0; 32],
    };
    fill_face_name(&mut lf.lf_face_name, family);
    unsafe { CreateFontIndirectW(&lf) }
}

fn resolve_ui_font_family(hdc: isize) -> String {
    let candidates = ["Microsoft YaHei UI", "Microsoft YaHei", "Segoe UI"];
    for cand in candidates {
        let hf = create_cleartype_font(cand, -16, FW_NORMAL);
        if hf == 0 {
            continue;
        }
        let old = unsafe { SelectObject(hdc, hf) };
        let mut face = [0u16; 64];
        let len = unsafe { GetTextFaceW(hdc, face.len() as i32, face.as_mut_ptr()) };
        unsafe {
            let _ = SelectObject(hdc, old);
            let _ = DeleteObject(hf);
        }
        if len > 0 {
            let actual = String::from_utf16_lossy(&face[..len as usize]);
            if actual.eq_ignore_ascii_case(cand) {
                return cand.to_string();
            }
        }
    }
    "Microsoft YaHei".to_string()
}

struct DibBuffer {
    hdc: isize,
    hbm: isize,
    old_hbm: isize,
    bits: *mut u8,
    width: i32,
    height: i32,
}

impl DibBuffer {
    fn new(ref_hdc: isize, width: u32, height: u32) -> Option<Self> {
        let w = width.max(1) as i32;
        let h = height.max(1) as i32;
        let hdc = unsafe { CreateCompatibleDC(ref_hdc) };
        if hdc == 0 {
            return None;
        }
        let bmi = BitmapInfo {
            bmi_header: BitmapInfoHeader {
                bi_size: size_of::<BitmapInfoHeader>() as u32,
                bi_width: w,
                bi_height: -h, // top-down DIB
                bi_planes: 1,
                bi_bit_count: 32,
                bi_compression: BI_RGB,
                bi_size_image: 0,
                bi_x_pels_per_meter: 0,
                bi_y_pels_per_meter: 0,
                bi_clr_used: 0,
                bi_clr_important: 0,
            },
            bmi_colors: [RgbQuad {
                rgb_blue: 0,
                rgb_green: 0,
                rgb_red: 0,
                rgb_reserved: 0,
            }],
        };
        let mut raw: *mut c_void = core::ptr::null_mut();
        let hbm = unsafe {
            CreateDIBSection(
                hdc,
                &bmi,
                DIB_RGB_COLORS,
                &mut raw,
                0,
                0,
            )
        };
        if hbm == 0 || raw.is_null() {
            unsafe {
                let _ = DeleteDC(hdc);
            }
            return None;
        }
        let old_hbm = unsafe { SelectObject(hdc, hbm) };
        Some(Self {
            hdc,
            hbm,
            old_hbm,
            bits: raw as *mut u8,
            width: w,
            height: h,
        })
    }

    fn pixels_mut(&mut self) -> &mut [u8] {
        let len = (self.width as usize) * (self.height as usize) * 4;
        unsafe { core::slice::from_raw_parts_mut(self.bits, len) }
    }

    fn pixels(&self) -> &[u8] {
        let len = (self.width as usize) * (self.height as usize) * 4;
        unsafe { core::slice::from_raw_parts(self.bits, len) }
    }

    fn copy_to_opaque_rgba(&self) -> Vec<u8> {
        unsafe {
            let _ = GdiFlush();
        }
        let src = self.pixels();
        let mut out = vec![0u8; src.len()];
        for (d, s) in out.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
            d[0] = s[2];
            d[1] = s[1];
            d[2] = s[0];
            d[3] = 255;
        }
        out
    }
}

impl Drop for DibBuffer {
    fn drop(&mut self) {
        if self.hdc != 0 {
            if self.old_hbm != 0 {
                unsafe {
                    let _ = SelectObject(self.hdc, self.old_hbm);
                }
            }
            if self.hbm != 0 {
                unsafe {
                    let _ = DeleteObject(self.hbm);
                }
            }
            unsafe {
                let _ = DeleteDC(self.hdc);
            }
        }
        self.bits = core::ptr::null_mut();
        self.hdc = 0;
        self.hbm = 0;
        self.old_hbm = 0;
    }
}

// =============================================================================
// Cached RGBA Image & Anti-Aliased SDF Pixel Canvas
// =============================================================================

#[derive(Clone)]
struct CachedImage {
    width: u32,
    height: u32,
    /// Premultiplied RGBA pixels (`len == width * height * 4`).
    premul_rgba: Vec<u8>,
}

impl CachedImage {
    fn from_premul(width: u32, height: u32, data: &[u8]) -> Option<Self> {
        let expected = (width as usize).checked_mul(height as usize)?.checked_mul(4)?;
        if width == 0 || height == 0 || data.len() < expected {
            return None;
        }
        Some(Self {
            width,
            height,
            premul_rgba: data[..expected].to_vec(),
        })
    }

    fn from_auto_rgba(width: u32, height: u32, data: &[u8]) -> Option<Self> {
        let expected = (width as usize).checked_mul(height as usize)?.checked_mul(4)?;
        if width == 0 || height == 0 || data.len() < expected {
            return None;
        }
        let slice = &data[..expected];
        let is_straight = slice
            .chunks_exact(4)
            .any(|p| p[3] < 250 && (p[0] > p[3] || p[1] > p[3] || p[2] > p[3]));
        let mut buf = slice.to_vec();
        if is_straight {
            for p in buf.chunks_exact_mut(4) {
                let a = p[3] as u32;
                p[0] = ((p[0] as u32 * a + 127) / 255) as u8;
                p[1] = ((p[1] as u32 * a + 127) / 255) as u8;
                p[2] = ((p[2] as u32 * a + 127) / 255) as u8;
            }
        }
        Some(Self {
            width,
            height,
            premul_rgba: buf,
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct RectF {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl RectF {
    const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    fn right(self) -> f32 {
        self.x + self.w
    }

    fn bottom(self) -> f32 {
        self.y + self.h
    }

    fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.right() && py >= self.y && py <= self.bottom()
    }
}

#[derive(Clone)]
struct TextItem {
    rect: RectF,
    text: String,
    font: FontKind,
    color: Color,
    align_h: TextAlignH,
    align_v: TextAlignV,
}

#[inline]
fn sd_rounded_box(px: f32, py: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let rr = r.min(hw).min(hh).max(0.0);
    let qx = (px - cx).abs() - (hw - rr);
    let qy = (py - cy).abs() - (hh - rr);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let inside = qx.max(qy).min(0.0);
    outside + inside - rr
}

#[inline]
fn sd_segment(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32) -> f32 {
    let vx = x1 - x0;
    let vy = y1 - y0;
    let wx = px - x0;
    let wy = py - y0;
    let len2 = vx * vx + vy * vy;
    let t = if len2 > 1e-6 {
        ((wx * vx + wy * vy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let dx = wx - vx * t;
    let dy = wy - vy * t;
    (dx * dx + dy * dy).sqrt()
}

struct Canvas<'a> {
    bgra: &'a mut [u8],
    width: i32,
    height: i32,
    dpi: f32,
    clip_x0: i32,
    clip_y0: i32,
    clip_x1: i32,
    clip_y1: i32,
}

impl<'a> Canvas<'a> {
    fn new(bgra: &'a mut [u8], width: i32, height: i32, dpi: f32) -> Self {
        Self {
            bgra,
            width,
            height,
            dpi,
            clip_x0: 0,
            clip_y0: 0,
            clip_x1: width,
            clip_y1: height,
        }
    }

    #[inline]
    fn set_clip_logical(&mut self, r: RectF) {
        self.clip_x0 = (r.x * self.dpi).floor().max(0.0) as i32;
        self.clip_y0 = (r.y * self.dpi).floor().max(0.0) as i32;
        self.clip_x1 = (r.right() * self.dpi).ceil().min(self.width as f32) as i32;
        self.clip_y1 = (r.bottom() * self.dpi).ceil().min(self.height as f32) as i32;
    }

    #[inline]
    fn reset_clip(&mut self) {
        self.clip_x0 = 0;
        self.clip_y0 = 0;
        self.clip_x1 = self.width;
        self.clip_y1 = self.height;
    }

    #[inline]
    fn blend_px(&mut self, x: i32, y: i32, c: Color, cov: f32) {
        if x < self.clip_x0 || x >= self.clip_x1 || y < self.clip_y0 || y >= self.clip_y1 {
            return;
        }
        let alpha = (c.a as f32 / 255.0) * cov;
        if alpha <= 0.002 {
            return;
        }
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        if idx + 3 >= self.bgra.len() {
            return;
        }
        if alpha >= 0.998 {
            self.bgra[idx] = c.b;
            self.bgra[idx + 1] = c.g;
            self.bgra[idx + 2] = c.r;
            self.bgra[idx + 3] = 255;
        } else {
            let inv = 1.0 - alpha;
            self.bgra[idx] = (c.b as f32 * alpha + self.bgra[idx] as f32 * inv + 0.5) as u8;
            self.bgra[idx + 1] = (c.g as f32 * alpha + self.bgra[idx + 1] as f32 * inv + 0.5) as u8;
            self.bgra[idx + 2] = (c.r as f32 * alpha + self.bgra[idx + 2] as f32 * inv + 0.5) as u8;
            self.bgra[idx + 3] = 255;
        }
    }

    fn fill_rect(&mut self, r: RectF, c: Color) {
        let x0 = ((r.x * self.dpi).round() as i32).max(self.clip_x0);
        let y0 = ((r.y * self.dpi).round() as i32).max(self.clip_y0);
        let x1 = ((r.right() * self.dpi).round() as i32).min(self.clip_x1);
        let y1 = ((r.bottom() * self.dpi).round() as i32).min(self.clip_y1);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        if c.a == 255 {
            let w = self.width as usize;
            for y in y0..y1 {
                let row = (y as usize) * w * 4;
                for x in x0..x1 {
                    let i = row + (x as usize) * 4;
                    if i + 3 < self.bgra.len() {
                        self.bgra[i] = c.b;
                        self.bgra[i + 1] = c.g;
                        self.bgra[i + 2] = c.r;
                        self.bgra[i + 3] = 255;
                    }
                }
            }
        } else {
            for y in y0..y1 {
                for x in x0..x1 {
                    self.blend_px(x, y, c, 1.0);
                }
            }
        }
    }

    fn fill_rounded_rect(&mut self, r: RectF, radius: f32, c: Color) {
        let x = r.x * self.dpi;
        let y = r.y * self.dpi;
        let w = r.w * self.dpi;
        let h = r.h * self.dpi;
        if w <= 0.0 || h <= 0.0 || c.a == 0 {
            return;
        }
        let rad = (radius * self.dpi).min(w * 0.5).min(h * 0.5).max(0.0);
        let hw = w * 0.5;
        let hh = h * 0.5;
        let cx = x + hw;
        let cy = y + hh;

        let x0 = ((x - 1.5).floor() as i32).max(self.clip_x0);
        let y0 = ((y - 1.5).floor() as i32).max(self.clip_y0);
        let x1 = ((x + w + 1.5).ceil() as i32).min(self.clip_x1);
        let y1 = ((y + h + 1.5).ceil() as i32).min(self.clip_y1);
        if x1 <= x0 || y1 <= y0 {
            return;
        }

        // Fast horizontal span boundaries: pure solid fill everywhere outside the 4 corner boxes!
        let in_x0 = ((x + 1.0).ceil() as i32).max(x0);
        let in_x1 = ((x + w - 1.0).floor() as i32).min(x1);
        let corner_pad = (rad + 1.5).ceil() as i32;
        let mid_y0 = ((y + rad + 1.0).ceil() as i32).max(y0);
        let mid_y1 = ((y + h - rad - 1.0).floor() as i32).min(y1);
        let mid_x0 = (x0 + corner_pad).min(in_x1).max(in_x0);
        let mid_x1 = (x1 - corner_pad).max(mid_x0).min(in_x1);
        let stride = self.width as usize;

        let write_span = |bgra: &mut [u8], py: i32, sx0: i32, sx1: i32| {
            if sx1 <= sx0 || py < 0 {
                return;
            }
            let row = (py as usize) * stride * 4;
            if c.a == 255 {
                let mut i = row + (sx0 as usize) * 4;
                let end = row + (sx1 as usize) * 4;
                if end <= bgra.len() {
                    while i < end {
                        bgra[i] = c.b;
                        bgra[i + 1] = c.g;
                        bgra[i + 2] = c.r;
                        bgra[i + 3] = 255;
                        i += 4;
                    }
                }
            } else {
                let af = c.a as f32 / 255.0;
                let inv = 1.0 - af;
                let mut i = row + (sx0 as usize) * 4;
                let end = row + (sx1 as usize) * 4;
                if end <= bgra.len() {
                    while i < end {
                        bgra[i] = (bgra[i] as f32 * inv + c.b as f32 * af) as u8;
                        bgra[i + 1] = (bgra[i + 1] as f32 * inv + c.g as f32 * af) as u8;
                        bgra[i + 2] = (bgra[i + 2] as f32 * inv + c.r as f32 * af) as u8;
                        bgra[i + 3] = 255;
                        i += 4;
                    }
                }
            }
        };

        for py in y0..y1 {
            if py >= mid_y0 && py < mid_y1 {
                write_span(self.bgra, py, in_x0, in_x1);
                if in_x0 > x0 {
                    let fy = py as f32 + 0.5;
                    for px in x0..in_x0 {
                        let d = sd_rounded_box(px as f32 + 0.5, fy, cx, cy, hw, hh, rad);
                        let cov = (0.5 - d).clamp(0.0, 1.0);
                        if cov > 0.0 {
                            self.blend_px(px, py, c, cov);
                        }
                    }
                }
                if x1 > in_x1 {
                    let fy = py as f32 + 0.5;
                    for px in in_x1..x1 {
                        let d = sd_rounded_box(px as f32 + 0.5, fy, cx, cy, hw, hh, rad);
                        let cov = (0.5 - d).clamp(0.0, 1.0);
                        if cov > 0.0 {
                            self.blend_px(px, py, c, cov);
                        }
                    }
                }
            } else {
                let fy = py as f32 + 0.5;
                let left_end = mid_x0.min(x1);
                for px in x0..left_end {
                    let d = sd_rounded_box(px as f32 + 0.5, fy, cx, cy, hw, hh, rad);
                    let cov = (0.5 - d).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        self.blend_px(px, py, c, cov);
                    }
                }
                if mid_x1 > mid_x0 && fy >= y + 1.0 && fy <= y + h - 1.0 {
                    write_span(self.bgra, py, mid_x0, mid_x1);
                } else if mid_x1 > mid_x0 {
                    for px in mid_x0..mid_x1 {
                        let d = sd_rounded_box(px as f32 + 0.5, fy, cx, cy, hw, hh, rad);
                        let cov = (0.5 - d).clamp(0.0, 1.0);
                        if cov > 0.0 {
                            self.blend_px(px, py, c, cov);
                        }
                    }
                }
                let right_start = mid_x1.max(left_end);
                for px in right_start..x1 {
                    let d = sd_rounded_box(px as f32 + 0.5, fy, cx, cy, hw, hh, rad);
                    let cov = (0.5 - d).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        self.blend_px(px, py, c, cov);
                    }
                }
            }
        }
    }

    fn fill_rounded_rect_vgrad(&mut self, r: RectF, radius: f32, top: Color, bot: Color) {
        let x = r.x * self.dpi;
        let y = r.y * self.dpi;
        let w = r.w * self.dpi;
        let h = (r.h * self.dpi).max(1.0);
        if w <= 0.0 {
            return;
        }
        let rad = (radius * self.dpi).min(w * 0.5).min(h * 0.5).max(0.0);
        let hw = w * 0.5;
        let hh = h * 0.5;
        let cx = x + hw;
        let cy = y + hh;

        let x0 = ((x - 1.5).floor() as i32).max(self.clip_x0);
        let y0 = ((y - 1.5).floor() as i32).max(self.clip_y0);
        let x1 = ((x + w + 1.5).ceil() as i32).min(self.clip_x1);
        let y1 = ((y + h + 1.5).ceil() as i32).min(self.clip_y1);
        if x1 <= x0 || y1 <= y0 {
            return;
        }

        let in_x0 = ((x + 1.0).ceil() as i32).max(x0);
        let in_x1 = ((x + w - 1.0).floor() as i32).min(x1);
        let mid_y0 = ((y + rad + 1.0).ceil() as i32).max(y0);
        let mid_y1 = ((y + h - rad - 1.0).floor() as i32).min(y1);
        let stride = self.width as usize;

        for py in y0..y1 {
            let fy = py as f32 + 0.5;
            let t = ((fy - y) / h.max(1.0)).clamp(0.0, 1.0);
            let c = Color::rgba(
                (top.r as f32 + (bot.r as f32 - top.r as f32) * t + 0.5) as u8,
                (top.g as f32 + (bot.g as f32 - top.g as f32) * t + 0.5) as u8,
                (top.b as f32 + (bot.b as f32 - top.b as f32) * t + 0.5) as u8,
                255,
            );
            if py >= mid_y0 && py < mid_y1 {
                let row = (py as usize) * stride * 4;
                let mut i = row + (in_x0 as usize) * 4;
                let end = row + (in_x1 as usize) * 4;
                if end <= self.bgra.len() {
                    while i < end {
                        self.bgra[i] = c.b;
                        self.bgra[i + 1] = c.g;
                        self.bgra[i + 2] = c.r;
                        self.bgra[i + 3] = 255;
                        i += 4;
                    }
                }
                for px in x0..in_x0 {
                    let d = sd_rounded_box(px as f32 + 0.5, fy, cx, cy, hw, hh, rad);
                    let cov = (0.5 - d).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        self.blend_px(px, py, c, cov);
                    }
                }
                for px in in_x1..x1 {
                    let d = sd_rounded_box(px as f32 + 0.5, fy, cx, cy, hw, hh, rad);
                    let cov = (0.5 - d).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        self.blend_px(px, py, c, cov);
                    }
                }
            } else {
                for px in x0..x1 {
                    let d = sd_rounded_box(px as f32 + 0.5, fy, cx, cy, hw, hh, rad);
                    let cov = (0.5 - d).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        self.blend_px(px, py, c, cov);
                    }
                }
            }
        }
    }

    fn fill_rounded_rect_shadow(&mut self, r: RectF, radius: f32, blur: f32, offset_y: f32, c: Color) {
        let x = r.x * self.dpi;
        let y = (r.y + offset_y) * self.dpi;
        let w = r.w * self.dpi;
        let h = r.h * self.dpi;
        let rad = (radius * self.dpi).min(w * 0.5).min(h * 0.5).max(0.0);
        let b = (blur * self.dpi).max(1.0);
        let hw = w * 0.5;
        let hh = h * 0.5;
        let cx = x + hw;
        let cy = y + hh;

        let x0 = ((x - b).floor() as i32).max(self.clip_x0);
        let y0 = ((y - b).floor() as i32).max(self.clip_y0);
        let x1 = ((x + w + b).ceil() as i32).min(self.clip_x1);
        let y1 = ((y + h + b).ceil() as i32).min(self.clip_y1);
        if x1 <= x0 || y1 <= y0 {
            return;
        }

        // Skip interior of the opaque card casting the shadow (~90% faster!)
        let skip_x0 = ((x + rad + 1.0).ceil() as i32).max(x0);
        let skip_x1 = ((x + w - rad - 1.0).floor() as i32).min(x1);
        let skip_y0 = ((y + rad + 1.0).ceil() as i32).max(y0);
        let skip_y1 = ((y + h - rad - 1.0).floor() as i32).min(y1);

        for py in y0..y1 {
            let fy = py as f32 + 0.5;
            if py >= skip_y0 && py < skip_y1 && skip_x1 > skip_x0 {
                for px in x0..skip_x0 {
                    let d = sd_rounded_box(px as f32 + 0.5, fy, cx, cy, hw, hh, rad);
                    if d < b {
                        let t = (1.0 - (d / b).clamp(0.0, 1.0)).powi(2);
                        self.blend_px(px, py, c, t);
                    }
                }
                for px in skip_x1..x1 {
                    let d = sd_rounded_box(px as f32 + 0.5, fy, cx, cy, hw, hh, rad);
                    if d < b {
                        let t = (1.0 - (d / b).clamp(0.0, 1.0)).powi(2);
                        self.blend_px(px, py, c, t);
                    }
                }
            } else {
                for px in x0..x1 {
                    let d = sd_rounded_box(px as f32 + 0.5, fy, cx, cy, hw, hh, rad);
                    if d < b {
                        let t = (1.0 - (d / b).clamp(0.0, 1.0)).powi(2);
                        self.blend_px(px, py, c, t);
                    }
                }
            }
        }
    }

    fn stroke_rounded_rect(&mut self, r: RectF, radius: f32, stroke_w: f32, c: Color) {
        let x = r.x * self.dpi;
        let y = r.y * self.dpi;
        let w = r.w * self.dpi;
        let h = r.h * self.dpi;
        let rad = (radius * self.dpi).min(w * 0.5).min(h * 0.5).max(0.0);
        let half_s = (stroke_w * self.dpi).max(1.0) * 0.5;
        let hw = w * 0.5;
        let hh = h * 0.5;
        let cx = x + hw;
        let cy = y + hh;

        let pad = half_s + 1.5;
        let x0 = ((x - pad).floor() as i32).max(self.clip_x0);
        let y0 = ((y - pad).floor() as i32).max(self.clip_y0);
        let x1 = ((x + w + pad).ceil() as i32).min(self.clip_x1);
        let y1 = ((y + h + pad).ceil() as i32).min(self.clip_y1);
        if x1 <= x0 || y1 <= y0 {
            return;
        }

        let skip_x0 = ((x + pad + 1.0).ceil() as i32).max(x0);
        let skip_x1 = ((x + w - pad - 1.0).floor() as i32).min(x1);
        let skip_y0 = ((y + pad + 1.0).ceil() as i32).max(y0);
        let skip_y1 = ((y + h - pad - 1.0).floor() as i32).min(y1);

        for py in y0..y1 {
            let fy = py as f32 + 0.5;
            if py >= skip_y0 && py < skip_y1 && skip_x1 > skip_x0 {
                for px in x0..skip_x0 {
                    let d = sd_rounded_box(px as f32 + 0.5, fy, cx, cy, hw, hh, rad).abs() - half_s;
                    let cov = (0.5 - d).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        self.blend_px(px, py, c, cov);
                    }
                }
                for px in skip_x1..x1 {
                    let d = sd_rounded_box(px as f32 + 0.5, fy, cx, cy, hw, hh, rad).abs() - half_s;
                    let cov = (0.5 - d).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        self.blend_px(px, py, c, cov);
                    }
                }
            } else {
                for px in x0..x1 {
                    let d = sd_rounded_box(px as f32 + 0.5, fy, cx, cy, hw, hh, rad).abs() - half_s;
                    let cov = (0.5 - d).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        self.blend_px(px, py, c, cov);
                    }
                }
            }
        }
    }

    fn fill_card(&mut self, r: RectF, radius: f32, fill: Color, border: Color, border_w: f32) {
        self.fill_rounded_rect_shadow(r, radius, 5.0, 2.0, SHADOW_SOFT);
        self.fill_rounded_rect(r, radius, fill);
        if border_w > 0.0 {
            self.stroke_rounded_rect(r, radius, border_w, border);
        }
    }

    fn fill_circle(&mut self, cx: f32, cy: f32, radius: f32, c: Color) {
        let scx = cx * self.dpi;
        let scy = cy * self.dpi;
        let sr = radius * self.dpi;
        let x0 = ((scx - sr - 1.5).floor() as i32).max(self.clip_x0);
        let y0 = ((scy - sr - 1.5).floor() as i32).max(self.clip_y0);
        let x1 = ((scx + sr + 1.5).ceil() as i32).min(self.clip_x1);
        let y1 = ((scy + sr + 1.5).ceil() as i32).min(self.clip_y1);
        for py in y0..y1 {
            let dy = py as f32 + 0.5 - scy;
            for px in x0..x1 {
                let dx = px as f32 + 0.5 - scx;
                let d = (dx * dx + dy * dy).sqrt() - sr;
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_px(px, py, c, cov);
                }
            }
        }
    }

    fn stroke_circle(&mut self, cx: f32, cy: f32, radius: f32, stroke_w: f32, c: Color) {
        let scx = cx * self.dpi;
        let scy = cy * self.dpi;
        let sr = radius * self.dpi;
        let half_s = (stroke_w * self.dpi).max(1.0) * 0.5;
        let pad = half_s + 1.5;
        let x0 = ((scx - sr - pad).floor() as i32).max(self.clip_x0);
        let y0 = ((scy - sr - pad).floor() as i32).max(self.clip_y0);
        let x1 = ((scx + sr + pad).ceil() as i32).min(self.clip_x1);
        let y1 = ((scy + sr + pad).ceil() as i32).min(self.clip_y1);
        for py in y0..y1 {
            let dy = py as f32 + 0.5 - scy;
            for px in x0..x1 {
                let dx = px as f32 + 0.5 - scx;
                let d = ((dx * dx + dy * dy).sqrt() - sr).abs() - half_s;
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_px(px, py, c, cov);
                }
            }
        }
    }

    fn fill_ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, c: Color) {
        let scx = cx * self.dpi;
        let scy = cy * self.dpi;
        let srx = (rx * self.dpi).max(0.5);
        let sry = (ry * self.dpi).max(0.5);
        let min_r = srx.min(sry);
        let x0 = ((scx - srx - 1.5).floor() as i32).max(self.clip_x0);
        let y0 = ((scy - sry - 1.5).floor() as i32).max(self.clip_y0);
        let x1 = ((scx + srx + 1.5).ceil() as i32).min(self.clip_x1);
        let y1 = ((scy + sry + 1.5).ceil() as i32).min(self.clip_y1);
        for py in y0..y1 {
            let ny = (py as f32 + 0.5 - scy) / sry;
            for px in x0..x1 {
                let nx = (px as f32 + 0.5 - scx) / srx;
                let d = ((nx * nx + ny * ny).sqrt() - 1.0) * min_r;
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_px(px, py, c, cov);
                }
            }
        }
    }

    fn draw_line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, stroke_w: f32, c: Color) {
        let sx0 = x0 * self.dpi;
        let sy0 = y0 * self.dpi;
        let sx1 = x1 * self.dpi;
        let sy1 = y1 * self.dpi;
        let half_s = (stroke_w * self.dpi).max(1.0) * 0.5;
        let pad = half_s + 1.5;
        let bx0 = (sx0.min(sx1) - pad).floor() as i32;
        let by0 = (sy0.min(sy1) - pad).floor() as i32;
        let bx1 = (sx0.max(sx1) + pad).ceil() as i32;
        let by1 = (sy0.max(sy1) + pad).ceil() as i32;
        let x_start = bx0.max(self.clip_x0);
        let y_start = by0.max(self.clip_y0);
        let x_end = bx1.min(self.clip_x1);
        let y_end = by1.min(self.clip_y1);
        for py in y_start..y_end {
            let fy = py as f32 + 0.5;
            for px in x_start..x_end {
                let fx = px as f32 + 0.5;
                let d = sd_segment(fx, fy, sx0, sy0, sx1, sy1) - half_s;
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_px(px, py, c, cov);
                }
            }
        }
    }

    fn draw_arc(
        &mut self,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        start_deg: f32,
        sweep_deg: f32,
        stroke_w: f32,
        c: Color,
    ) {
        let steps = ((sweep_deg.abs() / 12.0).ceil() as usize).clamp(4, 32);
        let mut prev_x = 0.0;
        let mut prev_y = 0.0;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let rad = (start_deg + sweep_deg * t).to_radians();
            let px = cx + rad.cos() * rx;
            let py = cy + rad.sin() * ry;
            if i > 0 {
                self.draw_line(prev_x, prev_y, px, py, stroke_w, c);
            }
            prev_x = px;
            prev_y = py;
        }
    }

    fn draw_hline(&mut self, x0: f32, x1: f32, y: f32, c: Color) {
        let py = (y * self.dpi).round() as i32;
        if py < self.clip_y0 || py >= self.clip_y1 {
            return;
        }
        let sx0 = ((x0 * self.dpi).round() as i32).max(self.clip_x0);
        let sx1 = ((x1 * self.dpi).round() as i32).min(self.clip_x1);
        for px in sx0..sx1 {
            self.blend_px(px, py, c, 1.0);
        }
    }

    fn fill_triangle(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, x2: f32, y2: f32, c: Color) {
        let ax = x0 * self.dpi;
        let ay = y0 * self.dpi;
        let bx = x1 * self.dpi;
        let by = y1 * self.dpi;
        let cx = x2 * self.dpi;
        let cy = y2 * self.dpi;
        let min_x = (ax.min(bx).min(cx) - 1.5).floor() as i32;
        let max_x = (ax.max(bx).max(cx) + 1.5).ceil() as i32;
        let min_y = (ay.min(by).min(cy) - 1.5).floor() as i32;
        let max_y = (ay.max(by).max(cy) + 1.5).ceil() as i32;
        let area = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
        if area.abs() < 1e-4 {
            return;
        }
        let sign = if area > 0.0 { 1.0 } else { -1.0 };

        let sx0 = min_x.max(self.clip_x0);
        let sy0 = min_y.max(self.clip_y0);
        let sx1 = max_x.min(self.clip_x1);
        let sy1 = max_y.min(self.clip_y1);

        for py in sy0..sy1 {
            let fy = py as f32 + 0.5;
            for px in sx0..sx1 {
                let fx = px as f32 + 0.5;
                let e0 = ((bx - ax) * (fy - ay) - (by - ay) * (fx - ax)) * sign;
                let e1 = ((cx - bx) * (fy - by) - (cy - by) * (fx - bx)) * sign;
                let e2 = ((ax - cx) * (fy - cy) - (ay - cy) * (fx - cx)) * sign;
                let l0 = ((bx - ax).powi(2) + (by - ay).powi(2)).sqrt().max(1.0);
                let l1 = ((cx - bx).powi(2) + (cy - by).powi(2)).sqrt().max(1.0);
                let l2 = ((ax - cx).powi(2) + (ay - cy).powi(2)).sqrt().max(1.0);
                let d_in = (e0 / l0).min(e1 / l1).min(e2 / l2);
                let cov = (d_in + 0.5).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_px(px, py, c, cov);
                }
            }
        }
    }

    /// Blits a premultiplied RGBA image fit-centered inside `dst` with optional rounded-rect mask.
    fn blit_image_fit(&mut self, img: &CachedImage, dst: RectF, pad: f32, mask_radius: f32) {
        let avail_w = (dst.w - pad * 2.0).max(1.0);
        let avail_h = (dst.h - pad * 2.0).max(1.0);
        let scale = (avail_w / img.width as f32).min(avail_h / img.height as f32);
        let dw = (img.width as f32 * scale * self.dpi).max(1.0);
        let dh = (img.height as f32 * scale * self.dpi).max(1.0);
        let dx = (dst.x + (dst.w - img.width as f32 * scale) * 0.5) * self.dpi;
        let dy = (dst.y + (dst.h - img.height as f32 * scale) * 0.5) * self.dpi;

        let mx = dst.x * self.dpi;
        let my = dst.y * self.dpi;
        let mhw = dst.w * self.dpi * 0.5;
        let mhh = dst.h * self.dpi * 0.5;
        let mcx = mx + mhw;
        let mcy = my + mhh;
        let mrad = mask_radius * self.dpi;

        let x0 = (dx.floor() as i32).max(self.clip_x0);
        let y0 = (dy.floor() as i32).max(self.clip_y0);
        let x1 = ((dx + dw).ceil() as i32).min(self.clip_x1);
        let y1 = ((dy + dh).ceil() as i32).min(self.clip_y1);

        let iw = img.width as i32;
        let ih = img.height as i32;
        let src = &img.premul_rgba;

        let sample_px = |sx: i32, sy: i32| -> [f32; 4] {
            let cx = sx.clamp(0, iw - 1) as usize;
            let cy = sy.clamp(0, ih - 1) as usize;
            let i = (cy * img.width as usize + cx) * 4;
            [
                src[i] as f32 / 255.0,
                src[i + 1] as f32 / 255.0,
                src[i + 2] as f32 / 255.0,
                src[i + 3] as f32 / 255.0,
            ]
        };

        for py in y0..y1 {
            let fy = py as f32 + 0.5;
            let v = ((fy - dy) / dh) * (img.height as f32) - 0.5;
            let sy0 = v.floor() as i32;
            let tv = (v - sy0 as f32).clamp(0.0, 1.0);
            for px in x0..x1 {
                let fx = px as f32 + 0.5;
                let mask_cov = if mrad > 0.0 {
                    (0.5 - sd_rounded_box(fx, fy, mcx, mcy, mhw, mhh, mrad)).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                if mask_cov <= 0.002 {
                    continue;
                }
                let u = ((fx - dx) / dw) * (img.width as f32) - 0.5;
                let sx0 = u.floor() as i32;
                let tu = (u - sx0 as f32).clamp(0.0, 1.0);

                let p00 = sample_px(sx0, sy0);
                let p10 = sample_px(sx0 + 1, sy0);
                let p01 = sample_px(sx0, sy0 + 1);
                let p11 = sample_px(sx0 + 1, sy0 + 1);

                let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
                let sr = lerp(lerp(p00[0], p10[0], tu), lerp(p01[0], p11[0], tu), tv) * mask_cov;
                let sg = lerp(lerp(p00[1], p10[1], tu), lerp(p01[1], p11[1], tu), tv) * mask_cov;
                let sb = lerp(lerp(p00[2], p10[2], tu), lerp(p01[2], p11[2], tu), tv) * mask_cov;
                let sa = (lerp(lerp(p00[3], p10[3], tu), lerp(p01[3], p11[3], tu), tv) * mask_cov)
                    .clamp(0.0, 1.0);

                if sa <= 0.002 {
                    continue;
                }
                let idx = ((py as usize) * (self.width as usize) + (px as usize)) * 4;
                if idx + 3 < self.bgra.len() {
                    let inv = 1.0 - sa;
                    let db = self.bgra[idx] as f32 / 255.0;
                    let dg = self.bgra[idx + 1] as f32 / 255.0;
                    let dr = self.bgra[idx + 2] as f32 / 255.0;
                    self.bgra[idx] = ((sb + db * inv).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                    self.bgra[idx + 1] = ((sg + dg * inv).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                    self.bgra[idx + 2] = ((sr + dr * inv).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                    self.bgra[idx + 3] = 255;
                }
            }
        }
    }
}

// =============================================================================
// Crisp Vector Icons & Fallback Art (Zero Emoji Tofu!)
// =============================================================================

fn draw_nav_icon(c: &mut Canvas<'_>, kind: usize, cx: f32, cy: f32, sz: f32, col: Color, bg: Color) {
    let r = sz * 0.5;
    let sw = 1.5;
    match kind {
        0 => {
            // Minimal cat head outline
            c.draw_line(cx - r * 0.80, cy - r * 0.05, cx - r * 0.82, cy - r * 0.82, sw, col);
            c.draw_line(cx - r * 0.82, cy - r * 0.82, cx - r * 0.30, cy - r * 0.48, sw, col);
            c.draw_line(cx - r * 0.30, cy - r * 0.48, cx + r * 0.30, cy - r * 0.48, sw, col);
            c.draw_line(cx + r * 0.30, cy - r * 0.48, cx + r * 0.82, cy - r * 0.82, sw, col);
            c.draw_line(cx + r * 0.82, cy - r * 0.82, cx + r * 0.80, cy - r * 0.05, sw, col);
            c.draw_arc(cx, cy + r * 0.14, r * 0.80, r * 0.68, 0.0, 180.0, sw, col);
        }
        1 => {
            // Minimal heart outline
            c.draw_arc(cx - r * 0.38, cy - r * 0.24, r * 0.40, r * 0.40, 180.0, 180.0, sw, col);
            c.draw_arc(cx + r * 0.38, cy - r * 0.24, r * 0.40, r * 0.40, 180.0, 180.0, sw, col);
            c.draw_line(cx - r * 0.78, cy - r * 0.18, cx, cy + r * 0.72, sw, col);
            c.draw_line(cx + r * 0.78, cy - r * 0.18, cx, cy + r * 0.72, sw, col);
        }
        2 => {
            // Sliders icon
            c.draw_line(cx - r * 0.85, cy - r * 0.42, cx + r * 0.85, cy - r * 0.42, sw, col);
            c.draw_line(cx - r * 0.85, cy + r * 0.42, cx + r * 0.85, cy + r * 0.42, sw, col);
            c.fill_circle(cx - r * 0.28, cy - r * 0.42, r * 0.28, bg);
            c.stroke_circle(cx - r * 0.28, cy - r * 0.42, r * 0.28, sw, col);
            c.fill_circle(cx + r * 0.28, cy + r * 0.42, r * 0.28, bg);
            c.stroke_circle(cx + r * 0.28, cy + r * 0.42, r * 0.28, sw, col);
        }
        _ => {
            // Play circle icon
            c.stroke_circle(cx, cy, r * 0.86, sw, col);
            c.fill_triangle(
                cx - r * 0.22,
                cy - r * 0.38,
                cx + r * 0.44,
                cy,
                cx - r * 0.22,
                cy + r * 0.38,
                col,
            );
        }
    }
}

fn draw_fish_icon(c: &mut Canvas<'_>, cx: f32, cy: f32, r: f32, col: Color, eye_bg: Color) {
    c.fill_ellipse(cx - r * 0.18, cy, r * 0.62, r * 0.40, col);
    c.fill_triangle(
        cx + r * 0.32,
        cy,
        cx + r * 0.90,
        cy - r * 0.44,
        cx + r * 0.90,
        cy + r * 0.44,
        col,
    );
    c.fill_circle(cx - r * 0.45, cy - r * 0.08, (r * 0.13).max(0.8), eye_bg);
}

fn draw_treat_icon(c: &mut Canvas<'_>, cx: f32, cy: f32, r: f32, col: Color) {
    c.draw_line(cx - r * 0.62, cy + r * 0.48, cx + r * 0.48, cy - r * 0.46, r * 0.42, col);
    c.fill_circle(cx + r * 0.50, cy - r * 0.48, r * 0.24, Color::rgb(252, 165, 165));
}

fn draw_laser_icon(c: &mut Canvas<'_>, cx: f32, cy: f32, r: f32) {
    c.fill_circle(cx, cy, r * 0.72, Color::rgba(255, 38, 68, 70));
    c.fill_circle(cx, cy, r * 0.42, Color::rgb(225, 29, 72));
    c.fill_circle(cx - r * 0.12, cy - r * 0.12, r * 0.16, Color::rgb(255, 240, 242));
}

fn draw_yarn_icon(c: &mut Canvas<'_>, cx: f32, cy: f32, r: f32, col: Color) {
    c.stroke_circle(cx, cy, r * 0.58, 1.4, col);
    c.draw_arc(cx, cy, r * 0.56, r * 0.34, 195.0, 150.0, 1.2, col);
    c.draw_arc(cx, cy, r * 0.34, r * 0.56, 290.0, 145.0, 1.2, col);
    c.draw_arc(cx + r * 0.55, cy + r * 0.42, r * 0.28, r * 0.24, 60.0, 170.0, 1.2, col);
}

fn draw_lock_icon(c: &mut Canvas<'_>, cx: f32, cy: f32, r: f32, col: Color) {
    c.draw_arc(cx, cy - r * 0.18, r * 0.36, r * 0.40, 180.0, 180.0, 1.3, col);
    c.fill_rounded_rect(RectF::new(cx - r * 0.50, cy - r * 0.12, r, r * 0.74), 1.8, col);
}

fn draw_check_icon(c: &mut Canvas<'_>, cx: f32, cy: f32, r: f32, sw: f32, col: Color) {
    c.draw_line(cx - r * 0.46, cy + r * 0.04, cx - r * 0.12, cy + r * 0.38, sw, col);
    c.draw_line(cx - r * 0.12, cy + r * 0.38, cx + r * 0.50, cy - r * 0.34, sw, col);
}

fn draw_pencil_icon(c: &mut Canvas<'_>, cx: f32, cy: f32, r: f32, col: Color) {
    c.draw_line(cx - r * 0.42, cy + r * 0.42, cx + r * 0.44, cy - r * 0.44, 1.9, col);
    c.fill_triangle(
        cx - r * 0.62,
        cy + r * 0.62,
        cx - r * 0.24,
        cy + r * 0.52,
        cx - r * 0.52,
        cy + r * 0.24,
        col,
    );
}

fn draw_heart_icon(c: &mut Canvas<'_>, cx: f32, cy: f32, r: f32, col: Color) {
    c.fill_circle(cx - r * 0.34, cy - r * 0.18, r * 0.40, col);
    c.fill_circle(cx + r * 0.34, cy - r * 0.18, r * 0.40, col);
    c.fill_triangle(
        cx - r * 0.72,
        cy - r * 0.04,
        cx + r * 0.72,
        cy - r * 0.04,
        cx,
        cy + r * 0.74,
        col,
    );
}

fn draw_accessory_icon(
    c: &mut Canvas<'_>,
    acc: CatAccessory,
    cx: f32,
    cy: f32,
    sz: f32,
    selected: bool,
) {
    let r = sz * 0.5;
    let stroke = if selected { WHITE } else { INK_SECONDARY };
    match acc {
        CatAccessory::None => {
            c.stroke_circle(cx, cy, r * 0.72, 1.5, stroke);
            c.draw_line(cx - r * 0.50, cy + r * 0.50, cx + r * 0.50, cy - r * 0.50, 1.5, stroke);
        }
        CatAccessory::BellCollar => {
            c.draw_arc(cx, cy - r * 0.12, r * 0.68, r * 0.42, 10.0, 160.0, 2.6, Color::rgb(220, 58, 58));
            c.fill_circle(cx, cy + r * 0.40, r * 0.34, Color::rgb(246, 198, 56));
            c.stroke_circle(cx, cy + r * 0.40, r * 0.34, 1.0, Color::rgb(176, 128, 22));
            c.fill_circle(cx, cy + r * 0.48, r * 0.10, Color::rgb(120, 74, 14));
        }
        CatAccessory::Scarf => {
            let mint = Color::rgb(98, 196, 168);
            let mint_d = Color::rgb(58, 148, 122);
            c.fill_rounded_rect(RectF::new(cx - r * 0.78, cy - r * 0.34, r * 1.56, r * 0.44), 3.0, mint);
            c.fill_rounded_rect(RectF::new(cx + r * 0.12, cy - r * 0.04, r * 0.38, r * 0.80), 2.2, mint_d);
            c.draw_line(cx - r * 0.45, cy - r * 0.30, cx - r * 0.45, cy + r * 0.06, 1.4, WHITE);
            c.draw_line(cx + r * 0.02, cy - r * 0.30, cx + r * 0.02, cy + r * 0.06, 1.4, WHITE);
        }
        CatAccessory::Sunglasses => {
            let lens = if selected { Color::rgb(230, 236, 246) } else { Color::rgb(32, 36, 44) };
            let rim = if selected { Color::rgb(180, 188, 204) } else { Color::rgb(104, 112, 126) };
            c.fill_rounded_rect(RectF::new(cx - r * 0.88, cy - r * 0.32, r * 0.78, r * 0.62), 3.2, lens);
            c.fill_rounded_rect(RectF::new(cx + r * 0.10, cy - r * 0.32, r * 0.78, r * 0.62), 3.2, lens);
            c.stroke_rounded_rect(RectF::new(cx - r * 0.88, cy - r * 0.32, r * 0.78, r * 0.62), 3.2, 1.2, rim);
            c.stroke_rounded_rect(RectF::new(cx + r * 0.10, cy - r * 0.32, r * 0.78, r * 0.62), 3.2, 1.2, rim);
            c.draw_line(cx - r * 0.12, cy - r * 0.10, cx + r * 0.12, cy - r * 0.10, 1.5, rim);
            c.draw_line(cx - r * 0.66, cy - r * 0.12, cx - r * 0.40, cy - r * 0.22, 1.1, WHITE);
        }
        CatAccessory::PinkBow => {
            let pink = Color::rgb(246, 140, 178);
            let pink_d = Color::rgb(218, 92, 138);
            c.fill_triangle(cx, cy, cx - r * 0.84, cy - r * 0.50, cx - r * 0.84, cy + r * 0.50, pink);
            c.fill_triangle(cx, cy, cx + r * 0.84, cy - r * 0.50, cx + r * 0.84, cy + r * 0.50, pink);
            c.fill_circle(cx, cy, r * 0.26, pink_d);
        }
        CatAccessory::Tangerine => {
            c.fill_ellipse(cx, cy + r * 0.10, r * 0.68, r * 0.58, Color::rgb(248, 152, 34));
            c.fill_ellipse(cx - r * 0.18, cy - r * 0.08, r * 0.24, r * 0.18, Color::rgba(255, 232, 180, 160));
            c.fill_ellipse(cx + r * 0.22, cy - r * 0.50, r * 0.34, r * 0.16, Color::rgb(58, 172, 72));
            c.draw_line(cx, cy - r * 0.40, cx + r * 0.04, cy - r * 0.66, 1.6, Color::rgb(96, 128, 42));
        }
        CatAccessory::Crown => {
            let gold = Color::rgb(248, 198, 52);
            let gold_d = Color::rgb(198, 140, 20);
            c.fill_rounded_rect(RectF::new(cx - r * 0.72, cy + r * 0.02, r * 1.44, r * 0.48), 1.8, gold);
            c.fill_triangle(cx - r * 0.72, cy + r * 0.06, cx - r * 0.72, cy - r * 0.54, cx - r * 0.22, cy + r * 0.06, gold);
            c.fill_triangle(cx - r * 0.32, cy + r * 0.06, cx, cy - r * 0.66, cx + r * 0.32, cy + r * 0.06, gold);
            c.fill_triangle(cx + r * 0.22, cy + r * 0.06, cx + r * 0.72, cy - r * 0.54, cx + r * 0.72, cy + r * 0.06, gold);
            c.fill_circle(cx, cy + r * 0.24, r * 0.14, Color::rgb(225, 48, 72));
            c.draw_hline(cx - r * 0.68, cx + r * 0.68, cy + r * 0.50, gold_d);
        }
        CatAccessory::Headphones => {
            let band = if selected { Color::rgb(228, 232, 240) } else { Color::rgb(52, 58, 72) };
            let cup = Color::rgb(246, 120, 74);
            c.draw_arc(cx, cy + r * 0.10, r * 0.72, r * 0.68, 180.0, 180.0, 2.2, band);
            c.fill_rounded_rect(RectF::new(cx - r * 0.88, cy - r * 0.08, r * 0.42, r * 0.72), 3.0, cup);
            c.fill_rounded_rect(RectF::new(cx + r * 0.46, cy - r * 0.08, r * 0.42, r * 0.72), 3.0, cup);
        }
        CatAccessory::Glasses => {
            let frame = if selected { WHITE } else { Color::rgb(28, 32, 42) };
            c.stroke_circle(cx - r * 0.44, cy + r * 0.04, r * 0.36, 1.5, frame);
            c.stroke_circle(cx + r * 0.44, cy + r * 0.04, r * 0.36, 1.5, frame);
            c.draw_line(cx - r * 0.08, cy + r * 0.02, cx + r * 0.08, cy + r * 0.02, 1.4, frame);
            c.draw_line(cx - r * 0.86, cy - r * 0.02, cx - r * 0.78, cy + r * 0.02, 1.3, frame);
            c.draw_line(cx + r * 0.78, cy + r * 0.02, cx + r * 0.86, cy - r * 0.02, 1.3, frame);
        }
        CatAccessory::Beret => {
            let cream = Color::rgb(224, 186, 138);
            let rim = Color::rgb(176, 132, 84);
            c.fill_ellipse(cx + r * 0.04, cy - r * 0.04, r * 0.82, r * 0.48, cream);
            c.fill_rounded_rect(RectF::new(cx - r * 0.62, cy + r * 0.24, r * 1.24, r * 0.24), 2.5, rim);
            c.draw_line(cx + r * 0.06, cy - r * 0.48, cx + r * 0.16, cy - r * 0.70, 1.7, rim);
        }
        CatAccessory::Hairclip => {
            let berry = Color::rgb(232, 62, 82);
            let leaf = Color::rgb(64, 174, 78);
            let clip = if selected { Color::rgb(230, 234, 242) } else { Color::rgb(156, 164, 178) };
            c.draw_line(cx - r * 0.78, cy + r * 0.22, cx + r * 0.78, cy + r * 0.22, 1.9, clip);
            c.fill_ellipse(cx, cy + r * 0.02, r * 0.44, r * 0.50, berry);
            c.fill_circle(cx - r * 0.14, cy - r * 0.04, 1.0, Color::rgb(254, 232, 146));
            c.fill_circle(cx + r * 0.14, cy + r * 0.08, 1.0, Color::rgb(254, 232, 146));
            c.fill_ellipse(cx - r * 0.20, cy - r * 0.44, r * 0.24, r * 0.12, leaf);
            c.fill_ellipse(cx + r * 0.20, cy - r * 0.44, r * 0.24, r * 0.12, leaf);
        }
    }
}

fn draw_cat_placeholder(c: &mut Canvas<'_>, skin: CatSkin, cx: f32, cy: f32, sz: f32) {
    let r = sz * 0.5;
    let (coat, point, inner_ear, eye) = match skin {
        CatSkin::Siamese => (
            Color::rgb(242, 229, 206),
            Color::rgb(68, 46, 38),
            Color::rgb(186, 134, 124),
            Color::rgb(96, 188, 246),
        ),
        CatSkin::SmokyTabby => (
            Color::rgb(68, 72, 82),
            Color::rgb(34, 37, 44),
            Color::rgb(138, 118, 128),
            Color::rgb(186, 214, 86),
        ),
    };
    // Soft floor shadow
    c.fill_ellipse(cx, cy + r * 0.68, r * 0.60, r * 0.16, SHADOW_COLOR);
    // Seated body
    c.fill_ellipse(cx, cy + r * 0.28, r * 0.52, r * 0.44, coat);
    // Curled tail
    c.draw_arc(cx + r * 0.34, cy + r * 0.46, r * 0.34, r * 0.20, 300.0, 190.0, r * 0.18, point);
    // Ears
    c.fill_triangle(
        cx - r * 0.56,
        cy - r * 0.16,
        cx - r * 0.62,
        cy - r * 0.86,
        cx - r * 0.14,
        cy - r * 0.48,
        point,
    );
    c.fill_triangle(
        cx + r * 0.56,
        cy - r * 0.16,
        cx + r * 0.62,
        cy - r * 0.86,
        cx + r * 0.14,
        cy - r * 0.48,
        point,
    );
    c.fill_triangle(
        cx - r * 0.48,
        cy - r * 0.24,
        cx - r * 0.52,
        cy - r * 0.68,
        cx - r * 0.22,
        cy - r * 0.44,
        inner_ear,
    );
    c.fill_triangle(
        cx + r * 0.48,
        cy - r * 0.24,
        cx + r * 0.52,
        cy - r * 0.68,
        cx + r * 0.22,
        cy - r * 0.44,
        inner_ear,
    );
    // Head
    c.fill_ellipse(cx, cy - r * 0.20, r * 0.58, r * 0.48, coat);
    if skin == CatSkin::Siamese {
        c.fill_ellipse(cx, cy - r * 0.12, r * 0.42, r * 0.30, point);
    } else {
        c.fill_rounded_rect(RectF::new(cx - r * 0.08, cy - r * 0.60, r * 0.16, r * 0.26), 2.0, point);
        c.fill_rounded_rect(RectF::new(cx - r * 0.28, cy - r * 0.54, r * 0.12, r * 0.20), 2.0, point);
        c.fill_rounded_rect(RectF::new(cx + r * 0.16, cy - r * 0.54, r * 0.12, r * 0.20), 2.0, point);
    }
    // Eyes
    for side in [-1.0f32, 1.0f32] {
        let ex = cx + side * r * 0.22;
        let ey = cy - r * 0.22;
        c.fill_circle(ex, ey, r * 0.13, eye);
        c.fill_circle(ex, ey, r * 0.07, INK_PRIMARY);
        c.fill_circle(ex - r * 0.04, ey - r * 0.04, (r * 0.04).max(0.8), WHITE);
    }
    // Nose
    c.fill_triangle(
        cx - r * 0.07,
        cy - r * 0.07,
        cx + r * 0.07,
        cy - r * 0.07,
        cx,
        cy + r * 0.01,
        Color::rgb(240, 152, 162),
    );
}

fn draw_bed_fallback_icon(c: &mut Canvas<'_>, skin: CatBedSkin, cx: f32, cy: f32, w: f32) {
    let r = w * 0.36;
    c.fill_ellipse(cx, cy + r * 0.42, r * 1.12, r * 0.28, SHADOW_COLOR);
    match skin {
        CatBedSkin::CloudCushion => {
            c.fill_ellipse(cx - r * 0.52, cy + r * 0.06, r * 0.52, r * 0.42, Color::rgb(252, 246, 234));
            c.fill_ellipse(cx + r * 0.52, cy + r * 0.06, r * 0.52, r * 0.42, Color::rgb(252, 246, 234));
            c.fill_ellipse(cx, cy - r * 0.04, r * 0.80, r * 0.46, WHITE);
            c.fill_ellipse(cx, cy + r * 0.12, r * 0.72, r * 0.28, Color::rgb(236, 214, 184));
        }
        CatBedSkin::WoodTent => {
            c.fill_triangle(cx - r * 0.92, cy + r * 0.42, cx, cy - r * 0.76, cx + r * 0.92, cy + r * 0.42, Color::rgb(226, 198, 158));
            c.fill_triangle(cx - r * 0.42, cy + r * 0.42, cx, cy - r * 0.18, cx + r * 0.42, cy + r * 0.42, Color::rgb(138, 98, 62));
            c.draw_line(cx - r * 0.92, cy + r * 0.42, cx, cy - r * 0.76, 1.8, Color::rgb(164, 118, 72));
            c.draw_line(cx + r * 0.92, cy + r * 0.42, cx, cy - r * 0.76, 1.8, Color::rgb(164, 118, 72));
        }
        CatBedSkin::FruitJelly => {
            c.fill_ellipse(cx, cy + r * 0.04, r * 0.94, r * 0.56, Color::rgb(252, 168, 52));
            c.fill_ellipse(cx, cy - r * 0.04, r * 0.66, r * 0.30, Color::rgb(255, 224, 158));
            c.fill_ellipse(cx + r * 0.56, cy - r * 0.44, r * 0.26, r * 0.12, Color::rgb(72, 178, 86));
        }
        CatBedSkin::CatTree => {
            c.fill_rounded_rect(RectF::new(cx - r * 0.86, cy + r * 0.24, r * 1.72, r * 0.24), 3.0, Color::rgb(212, 182, 146));
            c.fill_rounded_rect(RectF::new(cx - r * 0.52, cy - r * 0.36, r * 0.20, r * 0.64), 2.0, Color::rgb(186, 150, 108));
            c.fill_rounded_rect(RectF::new(cx + r * 0.30, cy - r * 0.14, r * 0.20, r * 0.42), 2.0, Color::rgb(186, 150, 108));
            c.fill_rounded_rect(RectF::new(cx - r * 0.82, cy - r * 0.50, r * 0.88, r * 0.22), 3.0, Color::rgb(236, 214, 186));
            c.fill_rounded_rect(RectF::new(cx + r * 0.02, cy - r * 0.22, r * 0.80, r * 0.20), 3.0, Color::rgb(226, 200, 168));
        }
    }
}

fn egg_badge_colors(id: EggId) -> (Color, Color) {
    match id {
        EggId::WindowMagnet => (Color::rgb(224, 242, 254), Color::rgb(2, 132, 199)),
        EggId::WindowPopUp => (Color::rgb(220, 252, 231), Color::rgb(22, 163, 74)),
        EggId::LiquidPancake => (Color::rgb(254, 243, 199), Color::rgb(217, 119, 6)),
        EggId::PaperGameOver => (Color::rgb(243, 232, 255), Color::rgb(147, 51, 234)),
        EggId::FlingBite => (Color::rgb(254, 226, 226), Color::rgb(220, 38, 38)),
        EggId::PortalHop => (Color::rgb(224, 231, 255), Color::rgb(79, 70, 229)),
        EggId::TreatLick => (Color::rgb(255, 237, 213), Color::rgb(234, 88, 12)),
        EggId::LaserHunt => (Color::rgb(255, 228, 230), Color::rgb(225, 29, 72)),
        EggId::CatBoxPlay => (Color::rgb(248, 234, 210), Color::rgb(160, 102, 48)),
        EggId::EdgePeekaboo => (Color::rgb(219, 234, 254), Color::rgb(37, 99, 235)),
        EggId::YarnBallSoccer => (Color::rgb(255, 228, 232), Color::rgb(220, 74, 92)),
        EggId::MidnightCompanion => (Color::rgb(232, 228, 252), Color::rgb(180, 122, 34)),
        EggId::ClipboardCourier => (Color::rgb(255, 243, 214), Color::rgb(224, 134, 18)),
        EggId::GlassBoop => (Color::rgb(255, 230, 238), Color::rgb(232, 92, 138)),
        EggId::FishTugOfWar => (Color::rgb(254, 241, 206), Color::rgb(217, 136, 18)),
        EggId::SpiderRighting => (Color::rgb(233, 236, 255), Color::rgb(92, 98, 216)),
        EggId::ButtWigglePounce => (Color::rgb(255, 232, 224), Color::rgb(225, 76, 52)),
        EggId::SunbeamNap => (Color::rgb(254, 245, 206), Color::rgb(217, 138, 12)),
        EggId::FocusBuddy => (Color::rgb(254, 228, 226), Color::rgb(216, 48, 48)),
        EggId::AiCoPilot => (Color::rgb(224, 240, 255), Color::rgb(37, 99, 235)),
    }
}

fn draw_egg_glyph(c: &mut Canvas<'_>, id: EggId, cx: f32, cy: f32, r: f32) {
    let (bg, fg) = egg_badge_colors(id);
    let sw = 1.6;
    match id {
        EggId::WindowMagnet => {
            c.stroke_rounded_rect(RectF::new(cx - r * 0.52, cy - r * 0.42, r * 1.04, r * 0.84), 2.0, sw, fg);
            c.draw_line(cx - r * 0.50, cy - r * 0.14, cx + r * 0.50, cy - r * 0.14, sw, fg);
        }
        EggId::WindowPopUp => {
            c.draw_line(cx, cy + r * 0.46, cx, cy - r * 0.40, sw, fg);
            c.draw_line(cx - r * 0.34, cy - r * 0.08, cx, cy - r * 0.42, sw, fg);
            c.draw_line(cx + r * 0.34, cy - r * 0.08, cx, cy - r * 0.42, sw, fg);
        }
        EggId::LiquidPancake => {
            c.fill_ellipse(cx, cy + r * 0.12, r * 0.58, r * 0.24, fg);
            c.fill_ellipse(cx, cy - r * 0.12, r * 0.32, r * 0.22, fg);
        }
        EggId::PaperGameOver => {
            c.draw_line(cx - r * 0.42, cy - r * 0.36, cx + r * 0.46, cy - r * 0.10, sw, fg);
            c.draw_line(cx + r * 0.46, cy - r * 0.10, cx - r * 0.10, cy + r * 0.44, sw, fg);
            c.draw_line(cx - r * 0.10, cy + r * 0.44, cx - r * 0.42, cy - r * 0.36, sw, fg);
        }
        EggId::FlingBite => {
            c.draw_line(cx + r * 0.12, cy - r * 0.48, cx - r * 0.26, cy + r * 0.02, sw, fg);
            c.draw_line(cx - r * 0.26, cy + r * 0.02, cx + r * 0.08, cy + r * 0.02, sw, fg);
            c.draw_line(cx + r * 0.08, cy + r * 0.02, cx - r * 0.14, cy + r * 0.48, sw, fg);
        }
        EggId::PortalHop => {
            c.stroke_circle(cx, cy, r * 0.44, sw, fg);
            c.fill_circle(cx, cy, r * 0.18, fg);
        }
        EggId::TreatLick => {
            c.draw_line(cx - r * 0.42, cy + r * 0.34, cx + r * 0.36, cy - r * 0.34, 2.2, fg);
            c.fill_circle(cx + r * 0.34, cy - r * 0.32, r * 0.16, fg);
        }
        EggId::LaserHunt => {
            draw_laser_icon(c, cx, cy, r * 0.72);
        }
        EggId::CatBoxPlay => {
            c.draw_line(cx - r * 0.58, cy - r * 0.04, cx, cy - r * 0.52, sw, fg);
            c.draw_line(cx, cy - r * 0.52, cx + r * 0.58, cy - r * 0.04, sw, fg);
            c.draw_line(cx - r * 0.42, cy - r * 0.14, cx - r * 0.42, cy + r * 0.42, sw, fg);
            c.draw_line(cx + r * 0.42, cy - r * 0.14, cx + r * 0.42, cy + r * 0.42, sw, fg);
            c.draw_line(cx - r * 0.44, cy + r * 0.42, cx + r * 0.44, cy + r * 0.42, sw, fg);
            c.draw_arc(cx, cy + r * 0.36, r * 0.22, r * 0.30, 180.0, 180.0, sw, fg);
        }
        EggId::EdgePeekaboo => {
            c.draw_line(cx - r * 0.32, cy - r * 0.50, cx - r * 0.32, cy + r * 0.50, sw, fg);
            c.draw_arc(cx - r * 0.24, cy + r * 0.12, r * 0.50, r * 0.34, -85.0, 170.0, sw, fg);
            c.fill_circle(cx + r * 0.06, cy + r * 0.10, r * 0.11, fg);
        }
        EggId::YarnBallSoccer => {
            draw_yarn_icon(c, cx, cy, r * 0.80, fg);
        }
        EggId::MidnightCompanion => {
            c.fill_circle(cx, cy, r * 0.44, fg);
            c.fill_circle(cx + r * 0.20, cy - r * 0.16, r * 0.38, bg);
            c.fill_circle(cx + r * 0.28, cy - r * 0.22, r * 0.11, fg);
        }
        EggId::ClipboardCourier | EggId::FishTugOfWar => {
            draw_fish_icon(c, cx, cy, r * 0.62, fg, bg);
        }
        EggId::GlassBoop => {
            c.fill_ellipse(cx, cy + r * 0.16, r * 0.32, r * 0.22, fg);
            c.fill_circle(cx - r * 0.38, cy - r * 0.12, r * 0.12, fg);
            c.fill_circle(cx - r * 0.14, cy - r * 0.32, r * 0.12, fg);
            c.fill_circle(cx + r * 0.14, cy - r * 0.32, r * 0.12, fg);
            c.fill_circle(cx + r * 0.38, cy - r * 0.12, r * 0.12, fg);
        }
        EggId::SpiderRighting => {
            c.draw_arc(cx, cy, r * 0.44, r * 0.44, 195.0, 170.0, sw, fg);
            c.fill_circle(cx, cy + r * 0.26, r * 0.14, fg);
        }
        EggId::ButtWigglePounce => {
            c.stroke_circle(cx, cy, r * 0.50, sw, fg);
            c.stroke_circle(cx, cy, r * 0.24, sw * 0.85, fg);
            c.fill_circle(cx, cy, r * 0.10, fg);
        }
        EggId::SunbeamNap => {
            c.fill_circle(cx, cy, r * 0.28, fg);
            for k in 0..8 {
                let ang = (k as f32) * core::f32::consts::FRAC_PI_4;
                let (sa, ca) = ang.sin_cos();
                c.draw_line(
                    cx + ca * r * 0.40,
                    cy + sa * r * 0.40,
                    cx + ca * r * 0.58,
                    cy + sa * r * 0.58,
                    1.3,
                    fg,
                );
            }
        }
        EggId::FocusBuddy => {
            c.fill_circle(cx, cy + r * 0.10, r * 0.42, fg);
            c.fill_ellipse(cx, cy - r * 0.34, r * 0.26, r * 0.12, ACCENT_GREEN);
            c.draw_line(cx, cy - r * 0.26, cx, cy - r * 0.52, 1.4, ACCENT_GREEN_DARK);
        }
        EggId::AiCoPilot => {
            c.stroke_rounded_rect(
                RectF::new(cx - r * 0.50, cy - r * 0.32, r * 1.00, r * 0.72),
                3.0,
                sw,
                fg,
            );
            c.draw_line(cx, cy - r * 0.32, cx, cy - r * 0.54, 1.3, fg);
            c.fill_circle(cx, cy - r * 0.56, r * 0.09, fg);
            c.fill_circle(cx - r * 0.20, cy + r * 0.04, r * 0.10, fg);
            c.fill_circle(cx + r * 0.20, cy + r * 0.04, r * 0.10, fg);
        }
    }
}

// =============================================================================
// Hit-Test Regions (Single Source of Truth with Layout/Render!)
// =============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HitId {
    NavTab(usize),
    StatusCard,
    BtnMinimize,
    BtnClose,
    DragArea,
    ScrollbarTrack,
    // Tab 0
    BtnTreat,
    BtnLaser,
    BtnYarn,
    BtnFishTug,
    EditSlot(usize),
    SelectPresetName(usize),
    BtnCustomCatName,
    SelectBreed(CatSkin),
    SelectAccessory(CatAccessory),
    ToggleCatBed,
    SelectBedLayout(CatBedLayout),
    SelectBedSkin(CatBedSkin),
    ScaleSlider,
    ScalePreset(usize),
    // Tab 1
    ToggleDualCat,
    PartnerSkinSeg(Option<CatSkin>),
    PrimaryPersonality(CatPersonality),
    PartnerPersonalityAuto,
    PartnerPersonality(CatPersonality),
    FollowModeSeg(FollowMode),
    ToggleWindowPerch,
    ToggleShoo,
    ToggleFatigue,
    BtnStandbyOrShoo,
    // Tab 2
    BtnFocus25,
    BtnFocus45,
    BtnStopFocus,
    ToggleSunbeamAuto,
    BtnToggleSunbeamNow,
    ToggleAiMonitor,
    BtnPreviewAi(u8),
    ToggleClickThrough,
    ToggleSound,
    ToggleKeyboard,
    ToggleImeAvoid,
    ToggleMusicVibe,
    ToggleAutoBigEggs,
    NightGlowSeg(NightGlowMode),
    WeatherSeg(WeatherMode),
    ToggleAutoStart,
    ToggleAutoHideFullscreen,
    TogglePaused,
    LangSeg(bool),
    // Tab 3
    ToggleShowBones,
    BtnCheckUpdate,
    BtnOpenCustomSkinFolder,
    BtnOpenLogFile,
}

#[derive(Clone, Copy)]
struct HitRegion {
    rect: RectF,
    id: HitId,
    clickable: bool,
}

struct SceneOutput {
    content_height: f32,
    hits: Vec<HitRegion>,
    content_texts: Vec<TextItem>,
    chrome_texts: Vec<TextItem>,
    slider_rect: Option<RectF>,
    scroll_thumb_rect: Option<RectF>,
    scroll_track_rect: Option<RectF>,
}

// =============================================================================
// Internal Mutable Window State
// =============================================================================

struct InnerState {
    hwnd: isize,
    visible: bool,
    dpi_scale: f32,
    client_w: u32,
    client_h: u32,
    active_tab: usize,
    scroll_y: f32,
    max_scroll: f32,
    hover: Option<HitId>,
    pressed: Option<HitId>,
    dragging_slider: bool,
    dragging_scrollbar: bool,
    scrollbar_grab_offset: f32,
    tracking_mouse_leave: bool,
    acc_unlock_hint: Option<String>,
    bed_unlock_hint: Option<String>,
    snap: SettingsSnapshot,
    commands: Vec<SettingsCommand>,
    cat_previews: [Option<CachedImage>; 2],
    bed_thumbs: [Option<CachedImage>; 4],
    backbuffer: Option<DibBuffer>,
    fonts: Option<FontSet>,
    big_icon: isize,
    small_icon: isize,
    last_slider_rect: Option<RectF>,
    last_thumb_rect: Option<RectF>,
    last_track_rect: Option<RectF>,
    last_hits: Vec<HitRegion>,
}

impl InnerState {
    fn new(snap: SettingsSnapshot) -> Self {
        Self {
            hwnd: 0,
            visible: false,
            dpi_scale: 1.0,
            client_w: WINDOW_LOGICAL_W as u32,
            client_h: WINDOW_LOGICAL_H as u32,
            active_tab: 0,
            scroll_y: 0.0,
            max_scroll: 0.0,
            hover: None,
            pressed: None,
            dragging_slider: false,
            dragging_scrollbar: false,
            scrollbar_grab_offset: 0.0,
            tracking_mouse_leave: false,
            acc_unlock_hint: None,
            bed_unlock_hint: None,
            snap,
            commands: Vec::new(),
            cat_previews: [None, None],
            bed_thumbs: [None, None, None, None],
            backbuffer: None,
            fonts: None,
            big_icon: 0,
            small_icon: 0,
            last_slider_rect: None,
            last_thumb_rect: None,
            last_track_rect: None,
            last_hits: Vec::new(),
        }
    }

    fn invalidate_hwnd(&self) {
        if self.hwnd != 0 {
            unsafe {
                let _ = InvalidateRect(self.hwnd, core::ptr::null(), 0);
            }
        }
    }

    fn ensure_backbuffer(&mut self, ref_hdc: isize) {
        let w = self.client_w.max(1);
        let h = self.client_h.max(1);
        let needs_bb = match &self.backbuffer {
            Some(bb) => bb.width != w as i32 || bb.height != h as i32,
            None => true,
        };
        if needs_bb {
            self.backbuffer = DibBuffer::new(ref_hdc, w, h);
        }
        let needs_fonts = match &self.fonts {
            Some(f) => (f.dpi - self.dpi_scale).abs() > 0.01,
            None => true,
        };
        if needs_fonts {
            let font_hdc = self
                .backbuffer
                .as_ref()
                .map(|b| b.hdc)
                .unwrap_or(ref_hdc);
            self.fonts = Some(FontSet::create(font_hdc, self.dpi_scale));
        }
    }

    fn clamp_scroll(&mut self, content_h: f32) {
        let vp_h = ((self.client_h as f32 / self.dpi_scale) - HEADER_H).max(1.0);
        self.max_scroll = (content_h - vp_h).max(0.0);
        self.scroll_y = self.scroll_y.clamp(0.0, self.max_scroll);
    }

    fn handle_capture_lost(&mut self) {
        let was_dragging_slider = self.dragging_slider;
        self.dragging_slider = false;
        self.dragging_scrollbar = false;
        self.pressed = None;
        if was_dragging_slider {
            let scale = self.snap.scale.clamp(MIN_SCALE, MAX_SCALE);
            self.commands.push(SettingsCommand::SetScale {
                scale,
                commit: true,
            });
        }
        self.invalidate_hwnd();
    }

    fn hit_test(&self, lx: f32, ly: f32) -> Option<HitRegion> {
        // Iterate reverse so top-most chrome/widgets win over background DragArea.
        for hr in self.last_hits.iter().rev() {
            if hr.rect.contains(lx, ly) {
                return Some(*hr);
            }
        }
        None
    }

    fn set_active_tab(&mut self, tab: usize) {
        let clamped = tab.min(3);
        if clamped != self.active_tab {
            self.active_tab = clamped;
            self.scroll_y = 0.0;
            self.hover = None;
            self.pressed = None;
            self.dragging_slider = false;
            self.dragging_scrollbar = false;
            self.refresh_layout_cache();
            self.invalidate_hwnd();
        }
    }

    fn scroll_by(&mut self, delta_logical_y: f32) {
        let prev = self.scroll_y;
        self.scroll_y = (self.scroll_y + delta_logical_y).clamp(0.0, self.max_scroll);
        if (self.scroll_y - prev).abs() > 0.01 {
            self.refresh_layout_cache();
            self.invalidate_hwnd();
        }
    }

    fn update_slider_from_x(&mut self, lx: f32, commit: bool) {
        let Some(sr) = self.last_slider_rect else {
            return;
        };
        let pad = 10.0;
        let t = ((lx - (sr.x + pad)) / (sr.w - pad * 2.0).max(1.0)).clamp(0.0, 1.0);
        let raw = MIN_SCALE + t * (MAX_SCALE - MIN_SCALE);
        let rounded = (raw * 100.0).round() / 100.0;
        let clamped = rounded.clamp(MIN_SCALE, MAX_SCALE);
        self.snap.scale = clamped;
        self.commands.push(SettingsCommand::SetScale {
            scale: clamped,
            commit,
        });
        self.invalidate_hwnd();
    }

    fn update_scroll_from_y(&mut self, ly: f32) {
        let (Some(track), Some(thumb)) = (self.last_track_rect, self.last_thumb_rect) else {
            return;
        };
        let travel = (track.h - thumb.h).max(1.0);
        let new_top = (ly - self.scrollbar_grab_offset - track.y).clamp(0.0, travel);
        let ratio = new_top / travel;
        self.scroll_y = (ratio * self.max_scroll).clamp(0.0, self.max_scroll);
        self.refresh_layout_cache();
        self.invalidate_hwnd();
    }

    fn apply_cat_name(&mut self, slot: usize, raw_name: String) {
        let s = if slot == 1 { 1 } else { 0 };
        let fallback = if s == 1 {
            DEFAULT_PARTNER_NAME
        } else {
            DEFAULT_PRIMARY_NAME
        };
        let clean = sanitize_cat_name(&raw_name, fallback);
        if s == 1 {
            self.snap.partner_name = clean.clone();
        } else {
            self.snap.primary_name = clean.clone();
        }
        self.commands.push(SettingsCommand::SetCatName {
            slot: s,
            name: clean,
        });
        self.refresh_layout_cache();
        self.invalidate_hwnd();
    }

    fn apply_click(&mut self, id: HitId) {
        match id {
            HitId::NavTab(idx) => self.set_active_tab(idx),
            HitId::StatusCard => {
                if self.snap.in_self_play || self.snap.in_corner_shoo {
                    self.commands.push(SettingsCommand::ToggleStandbyOrShoo);
                } else {
                    self.snap.paused = !self.snap.paused;
                    self.commands.push(SettingsCommand::TogglePause);
                }
            }
            HitId::BtnMinimize => {
                if self.hwnd != 0 {
                    unsafe {
                        let _ = ShowWindow(self.hwnd, SW_MINIMIZE);
                    }
                }
            }
            HitId::BtnClose => {
                self.visible = false;
                if self.hwnd != 0 {
                    unsafe {
                        let _ = ShowWindow(self.hwnd, SW_HIDE);
                    }
                }
            }
            HitId::DragArea | HitId::ScrollbarTrack | HitId::ScaleSlider => {}
            HitId::BtnTreat => {
                if self.snap.treat_active
                    || (!self.snap.paused && self.snap.fish_count >= TREAT_STICK_COST)
                {
                    self.commands.push(SettingsCommand::ToggleTreatStick);
                }
            }
            HitId::BtnLaser => {
                if self.snap.laser_active || !self.snap.paused {
                    self.commands.push(SettingsCommand::ToggleLaserPointer);
                }
            }
            HitId::BtnYarn => {
                if self.snap.yarn_active || !self.snap.paused {
                    self.commands.push(SettingsCommand::ToggleYarnBall);
                }
            }
            HitId::BtnFishTug => {
                if self.snap.fish_tug_active || !self.snap.paused {
                    self.commands.push(SettingsCommand::ToggleFishTug);
                }
            }
            HitId::EditSlot(slot) => {
                let s = if slot == 1 { 1 } else { 0 };
                self.snap.editing_slot = s;
                self.acc_unlock_hint = None;
                self.commands.push(SettingsCommand::SetEditingSlot(s));
            }
            HitId::SelectPresetName(idx) => {
                if let Some(&preset) = QUICK_CAT_NAMES.get(idx) {
                    let slot = self.snap.effective_editing_slot();
                    self.apply_cat_name(slot, preset.to_string());
                    return;
                }
            }
            HitId::BtnCustomCatName => {
                // Handled outside RefCell borrow in settings_wnd_proc (modal Win32 input dialog).
                return;
            }
            HitId::SelectBreed(skin) => {
                let slot = self.snap.effective_editing_slot();
                if slot == 1 {
                    self.snap.partner_skin = Some(skin);
                } else {
                    self.snap.skin = skin;
                }
                self.commands.push(SettingsCommand::SelectSkin { slot, skin });
            }
            HitId::SelectAccessory(acc) => {
                let slot = self.snap.effective_editing_slot();
                if self.snap.is_accessory_unlocked(acc)
                    || self.snap.fish_count >= accessory_price(acc)
                {
                    self.acc_unlock_hint = None;
                    if slot == 1 {
                        self.snap.partner_accessory = acc;
                    } else {
                        self.snap.accessory = acc;
                    }
                    self.commands.push(SettingsCommand::SelectAccessory {
                        slot,
                        accessory: acc,
                    });
                } else {
                    let need = accessory_price(acc).saturating_sub(self.snap.fish_count);
                    self.acc_unlock_hint = Some(if self.snap.is_chinese {
                        format!("还差 {} 条小鱼干，敲键盘/摸头可轻松积攒", need)
                    } else {
                        format!("Need {} more fish treats (type or pet to earn)", need)
                    });
                }
            }
            HitId::ToggleCatBed => {
                self.snap.cat_bed_enabled = !self.snap.cat_bed_enabled;
                self.commands
                    .push(SettingsCommand::SetCatBedEnabled(self.snap.cat_bed_enabled));
            }
            HitId::SelectBedLayout(layout) => {
                self.snap.cat_bed_layout = layout;
                self.commands.push(SettingsCommand::SetCatBedLayout(layout));
            }
            HitId::SelectBedSkin(skin) => {
                if self.snap.is_bed_skin_unlocked(skin) || self.snap.fish_count >= skin.price() {
                    self.bed_unlock_hint = None;
                    self.snap.cat_bed_skin = skin;
                    self.commands.push(SettingsCommand::SelectCatBedSkin(skin));
                } else {
                    let need = skin.price().saturating_sub(self.snap.fish_count);
                    self.bed_unlock_hint = Some(if self.snap.is_chinese {
                        format!("还差 {} 条小鱼干，敲键盘/摸头可轻松积攒", need)
                    } else {
                        format!("Need {} more fish treats to unlock", need)
                    });
                }
            }
            HitId::ScalePreset(idx) => {
                if let Some(&val) = SCALE_PRESETS.get(idx) {
                    self.snap.scale = val;
                    self.commands.push(SettingsCommand::SetScale {
                        scale: val,
                        commit: true,
                    });
                }
            }
            HitId::ToggleDualCat => {
                self.snap.dual_cat_enabled = !self.snap.dual_cat_enabled;
                if !self.snap.dual_cat_enabled {
                    self.snap.editing_slot = 0;
                }
                self.commands
                    .push(SettingsCommand::SetDualCatEnabled(self.snap.dual_cat_enabled));
            }
            HitId::PartnerSkinSeg(opt) => {
                self.snap.partner_skin = opt;
                self.commands.push(SettingsCommand::SetPartnerSkinOverride(opt));
            }
            HitId::PrimaryPersonality(p) => {
                self.snap.personality = p;
                self.commands.push(SettingsCommand::SetPersonality {
                    slot: 0,
                    personality: p,
                });
            }
            HitId::PartnerPersonalityAuto => {
                self.snap.partner_personality = None;
                self.commands.push(SettingsCommand::SetPartnerPersonalityAuto);
            }
            HitId::PartnerPersonality(p) => {
                self.snap.partner_personality = Some(p);
                self.commands.push(SettingsCommand::SetPersonality {
                    slot: 1,
                    personality: p,
                });
            }
            HitId::FollowModeSeg(mode) => {
                self.snap.follow_mode = mode;
                self.commands.push(SettingsCommand::SetFollowMode(mode));
            }
            HitId::ToggleWindowPerch => {
                self.snap.window_perch_enabled = !self.snap.window_perch_enabled;
                self.commands.push(SettingsCommand::SetWindowPerchEnabled(
                    self.snap.window_perch_enabled,
                ));
            }
            HitId::ToggleShoo => {
                self.snap.shoo_enabled = !self.snap.shoo_enabled;
                self.commands
                    .push(SettingsCommand::SetShooEnabled(self.snap.shoo_enabled));
            }
            HitId::ToggleFatigue => {
                self.snap.fatigue_enabled = !self.snap.fatigue_enabled;
                self.commands
                    .push(SettingsCommand::SetFatigueEnabled(self.snap.fatigue_enabled));
            }
            HitId::BtnStandbyOrShoo => {
                self.commands.push(SettingsCommand::ToggleStandbyOrShoo);
            }
            HitId::BtnFocus25 => {
                self.snap.focus_active = true;
                self.snap.focus_remaining_mins = 25;
                self.commands.push(SettingsCommand::StartFocus(25));
            }
            HitId::BtnFocus45 => {
                self.snap.focus_active = true;
                self.snap.focus_remaining_mins = 45;
                self.commands.push(SettingsCommand::StartFocus(45));
            }
            HitId::BtnStopFocus => {
                self.snap.focus_active = false;
                self.snap.focus_remaining_mins = 0;
                self.commands.push(SettingsCommand::StopFocus);
            }
            HitId::ToggleSunbeamAuto => {
                self.snap.sunbeam_auto_enabled = !self.snap.sunbeam_auto_enabled;
                self.commands.push(SettingsCommand::ToggleSunbeamAuto(
                    self.snap.sunbeam_auto_enabled,
                ));
            }
            HitId::BtnToggleSunbeamNow => {
                self.snap.sunbeam_active = !self.snap.sunbeam_active;
                self.commands.push(SettingsCommand::ToggleSunbeamNow);
            }
            HitId::ToggleAiMonitor => {
                self.snap.ai_monitor_enabled = !self.snap.ai_monitor_enabled;
                self.commands
                    .push(SettingsCommand::ToggleAiMonitor(self.snap.ai_monitor_enabled));
            }
            HitId::BtnPreviewAi(code) => {
                self.commands.push(SettingsCommand::PreviewAiStatus(code));
            }
            HitId::ToggleClickThrough => {
                self.snap.click_through = !self.snap.click_through;
                self.commands
                    .push(SettingsCommand::SetClickThrough(self.snap.click_through));
            }
            HitId::ToggleSound => {
                self.snap.sound_muted = !self.snap.sound_muted;
                self.commands
                    .push(SettingsCommand::SetSoundMuted(self.snap.sound_muted));
            }
            HitId::ToggleKeyboard => {
                self.snap.keyboard_enabled = !self.snap.keyboard_enabled;
                self.commands
                    .push(SettingsCommand::SetKeyboardEnabled(self.snap.keyboard_enabled));
            }
            HitId::ToggleImeAvoid => {
                self.snap.ime_avoid_enabled = !self.snap.ime_avoid_enabled;
                self.commands
                    .push(SettingsCommand::SetImeAvoidEnabled(self.snap.ime_avoid_enabled));
            }
            HitId::ToggleMusicVibe => {
                self.snap.music_vibe_enabled = !self.snap.music_vibe_enabled;
                self.commands.push(SettingsCommand::SetMusicVibeEnabled(
                    self.snap.music_vibe_enabled,
                ));
            }
            HitId::ToggleAutoBigEggs => {
                self.snap.auto_big_eggs_enabled = !self.snap.auto_big_eggs_enabled;
                self.commands.push(SettingsCommand::SetAutoBigEggsEnabled(
                    self.snap.auto_big_eggs_enabled,
                ));
            }
            HitId::NightGlowSeg(mode) => {
                self.snap.night_glow_mode = mode;
                self.commands.push(SettingsCommand::SetNightGlowMode(mode));
            }
            HitId::WeatherSeg(mode) => {
                self.snap.micro_weather_mode = mode;
                self.commands.push(SettingsCommand::SetWeatherMode(mode));
            }
            HitId::ToggleAutoStart => {
                self.snap.auto_start = !self.snap.auto_start;
                self.commands
                    .push(SettingsCommand::SetAutoStart(self.snap.auto_start));
            }
            HitId::ToggleAutoHideFullscreen => {
                self.snap.autohide_fullscreen = !self.snap.autohide_fullscreen;
                self.commands.push(SettingsCommand::SetAutoHideFullscreen(
                    self.snap.autohide_fullscreen,
                ));
            }
            HitId::TogglePaused => {
                self.snap.paused = !self.snap.paused;
                self.commands.push(SettingsCommand::TogglePause);
            }
            HitId::LangSeg(zh) => {
                if self.snap.is_chinese != zh {
                    self.snap.is_chinese = zh;
                    self.acc_unlock_hint = None;
                    self.bed_unlock_hint = None;
                    self.commands.push(SettingsCommand::SetLanguageChinese(zh));
                }
            }
            HitId::ToggleShowBones => {
                self.snap.show_bones = !self.snap.show_bones;
                self.commands
                    .push(SettingsCommand::SetShowBones(self.snap.show_bones));
            }
            HitId::BtnCheckUpdate => {
                self.commands.push(SettingsCommand::CheckUpdate);
            }
            HitId::BtnOpenCustomSkinFolder => {
                self.commands.push(SettingsCommand::OpenCustomSkinFolder);
            }
            HitId::BtnOpenLogFile => {
                self.commands.push(SettingsCommand::OpenLogFile);
            }
        }
        self.refresh_layout_cache();
        self.invalidate_hwnd();
    }

    fn refresh_layout_cache(&mut self) {
        let mut dummy = vec![0u8; 4];
        let mut c = Canvas::new(&mut dummy, 1, 1, 1.0);
        let scene = render_scene(
            &mut c,
            &self.snap,
            &self.cat_previews,
            &self.bed_thumbs,
            self.active_tab,
            self.scroll_y,
            self.hover,
            self.pressed,
            self.acc_unlock_hint.as_deref(),
            self.bed_unlock_hint.as_deref(),
            self.client_w as f32 / self.dpi_scale,
            self.client_h as f32 / self.dpi_scale,
            true,
        );
        self.clamp_scroll(scene.content_height);
        self.last_hits = scene.hits;
        self.last_slider_rect = scene.slider_rect;
        self.last_thumb_rect = scene.scroll_thumb_rect;
        self.last_track_rect = scene.scroll_track_rect;
    }

    fn paint_into_backbuffer(&mut self) {
        let Some(ref mut bb) = self.backbuffer else {
            return;
        };
        let log_w = self.client_w as f32 / self.dpi_scale;
        let log_h = self.client_h as f32 / self.dpi_scale;
        let (bb_w, bb_h) = (bb.width, bb.height);
        let mut canvas = Canvas::new(bb.pixels_mut(), bb_w, bb_h, self.dpi_scale);
        let scene = render_scene(
            &mut canvas,
            &self.snap,
            &self.cat_previews,
            &self.bed_thumbs,
            self.active_tab,
            self.scroll_y,
            self.hover,
            self.pressed,
            self.acc_unlock_hint.as_deref(),
            self.bed_unlock_hint.as_deref(),
            log_w,
            log_h,
            false,
        );
        self.clamp_scroll(scene.content_height);
        self.last_hits = scene.hits;
        self.last_slider_rect = scene.slider_rect;
        self.last_thumb_rect = scene.scroll_thumb_rect;
        self.last_track_rect = scene.scroll_track_rect;

        if let (Some(bb), Some(fonts)) = (&self.backbuffer, &self.fonts) {
            let vp_clip = RectF::new(SIDEBAR_W, HEADER_H, (log_w - SIDEBAR_W).max(0.0), (log_h - HEADER_H).max(0.0));
            flush_texts_gdi(bb.hdc, fonts, &scene.content_texts, Some(vp_clip));
            flush_texts_gdi(bb.hdc, fonts, &scene.chrome_texts, None);
        }
    }
}

fn flush_texts_gdi(hdc: isize, fonts: &FontSet, items: &[TextItem], clip: Option<RectF>) {
    if items.is_empty() {
        return;
    }
    let saved = unsafe { SaveDC(hdc) };
    unsafe {
        let _ = SetBkMode(hdc, TRANSPARENT_BK);
    }
    if let Some(cr) = clip {
        unsafe {
            let _ = IntersectClipRect(
                hdc,
                (cr.x * fonts.dpi).floor() as i32,
                (cr.y * fonts.dpi).floor() as i32,
                (cr.right() * fonts.dpi).ceil() as i32,
                (cr.bottom() * fonts.dpi).ceil() as i32,
            );
        }
    }
    let mut active_font = 0isize;
    for item in items {
        if item.text.is_empty() || item.rect.w <= 0.5 || item.rect.h <= 0.5 {
            continue;
        }
        if let Some(cr) = clip {
            if item.rect.bottom() < cr.y || item.rect.y > cr.bottom() {
                continue;
            }
        }
        let hf = fonts.get(item.font);
        if hf != 0 && hf != active_font {
            unsafe {
                let _ = SelectObject(hdc, hf);
            }
            active_font = hf;
        }
        unsafe {
            let _ = SetTextColor(hdc, item.color.to_colorref());
        }
        let mut rc = WinRect {
            left: (item.rect.x * fonts.dpi).round() as i32,
            top: (item.rect.y * fonts.dpi).round() as i32,
            right: (item.rect.right() * fonts.dpi).round() as i32,
            bottom: (item.rect.bottom() * fonts.dpi).round() as i32,
        };
        let mut flags = DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS;
        flags |= match item.align_h {
            TextAlignH::Left => DT_LEFT,
            TextAlignH::Center => DT_CENTER,
            TextAlignH::Right => DT_RIGHT,
        };
        flags |= match item.align_v {
            TextAlignV::Center => DT_VCENTER,
        };
        let utf16: Vec<u16> = item.text.encode_utf16().collect();
        unsafe {
            let _ = DrawTextW(hdc, utf16.as_ptr(), utf16.len() as i32, &mut rc, flags);
        }
    }
    if saved != 0 {
        unsafe {
            let _ = RestoreDC(hdc, saved);
        }
    }
}

// =============================================================================
// Scene Renderer (Shared by Live Win32 Window & `render_to_rgba` Offscreen QA)
// =============================================================================

#[allow(clippy::too_many_arguments)]
fn render_scene(
    c: &mut Canvas<'_>,
    snap: &SettingsSnapshot,
    cat_previews: &[Option<CachedImage>; 2],
    bed_thumbs: &[Option<CachedImage>; 4],
    active_tab: usize,
    scroll_y: f32,
    hover: Option<HitId>,
    pressed: Option<HitId>,
    acc_unlock_hint: Option<&str>,
    bed_unlock_hint: Option<&str>,
    win_w: f32,
    win_h: f32,
    layout_only: bool,
) -> SceneOutput {
    let mut hits = Vec::with_capacity(96);
    let mut content_texts = Vec::with_capacity(160);
    let mut chrome_texts = Vec::with_capacity(32);
    let mut slider_rect = None;

    let vp_rect = RectF::new(SIDEBAR_W, HEADER_H, (win_w - SIDEBAR_W).max(1.0), (win_h - HEADER_H).max(1.0));

    // 1. Background canvas for right viewport
    if !layout_only {
        c.reset_clip();
        c.fill_rect(vp_rect, BG_CANVAS);
        c.set_clip_logical(vp_rect);
    }

    // 2. Scrollable right tab content
    let card_x = SIDEBAR_W + CONTENT_PAD_X;
    let card_w = (win_w - SIDEBAR_W - CONTENT_PAD_X - CONTENT_RIGHT_RESERVE).max(200.0);
    let start_y = HEADER_H + 16.0 - scroll_y;

    let end_y = match active_tab {
        0 => build_appearance_tab(
            c,
            snap,
            cat_previews,
            bed_thumbs,
            card_x,
            start_y,
            card_w,
            hover,
            pressed,
            acc_unlock_hint,
            bed_unlock_hint,
            layout_only,
            &mut hits,
            &mut content_texts,
            &mut slider_rect,
        ),
        1 => build_behavior_tab(
            c,
            snap,
            card_x,
            start_y,
            card_w,
            hover,
            pressed,
            layout_only,
            &mut hits,
            &mut content_texts,
        ),
        2 => build_system_tab(
            c,
            snap,
            card_x,
            start_y,
            card_w,
            hover,
            pressed,
            layout_only,
            &mut hits,
            &mut content_texts,
        ),
        _ => build_play_about_tab(
            c,
            snap,
            cat_previews,
            card_x,
            start_y,
            card_w,
            hover,
            pressed,
            layout_only,
            &mut hits,
            &mut content_texts,
        ),
    };

    let content_height = (end_y + scroll_y - HEADER_H) + 18.0;
    let max_scroll = (content_height - vp_rect.h).max(0.0);
    let clamped_scroll = scroll_y.clamp(0.0, max_scroll);

    // Filter out-of-viewport hit regions so clicking hidden scrolled items never fires
    hits.retain(|hr| {
        hr.rect.bottom() > vp_rect.y && hr.rect.y < vp_rect.bottom() && hr.rect.right() > vp_rect.x
    });

    // 3. Sleek overlay scrollbar
    let mut scroll_thumb_rect = None;
    let mut scroll_track_rect = None;
    if max_scroll > 1.0 {
        let track = RectF::new(win_w - 14.0, HEADER_H + 8.0, 10.0, (vp_rect.h - 16.0).max(24.0));
        let view_ratio = (vp_rect.h / content_height.max(1.0)).clamp(0.12, 1.0);
        let thumb_h = (track.h * view_ratio).max(34.0);
        let travel = (track.h - thumb_h).max(1.0);
        let thumb_y = track.y + travel * (clamped_scroll / max_scroll);
        let thumb_w = if hover == Some(HitId::ScrollbarTrack) { 6.0 } else { 4.2 };
        let thumb = RectF::new(track.x + (track.w - thumb_w) * 0.5, thumb_y, thumb_w, thumb_h);
        if !layout_only {
            let alpha = if hover == Some(HitId::ScrollbarTrack) { 150 } else { 78 };
            c.fill_rounded_rect(thumb, thumb_w * 0.5, Color::rgba(90, 98, 114, alpha));
        }
        hits.push(HitRegion {
            rect: track,
            id: HitId::ScrollbarTrack,
            clickable: true,
        });
        scroll_track_rect = Some(track);
        scroll_thumb_rect = Some(thumb);
    }

    // 4. Left Sidebar & Right Header (drawn on top, unclipped)
    if !layout_only {
        c.reset_clip();
    }
    build_chrome(
        c,
        snap,
        cat_previews,
        active_tab,
        hover,
        pressed,
        win_w,
        win_h,
        layout_only,
        &mut hits,
        &mut chrome_texts,
    );

    SceneOutput {
        content_height,
        hits,
        content_texts,
        chrome_texts,
        slider_rect,
        scroll_thumb_rect,
        scroll_track_rect,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_chrome(
    c: &mut Canvas<'_>,
    snap: &SettingsSnapshot,
    cat_previews: &[Option<CachedImage>; 2],
    active_tab: usize,
    hover: Option<HitId>,
    pressed: Option<HitId>,
    win_w: f32,
    win_h: f32,
    layout_only: bool,
    hits: &mut Vec<HitRegion>,
    texts: &mut Vec<TextItem>,
) {
    // Sidebar background + hairline divider
    let sidebar = RectF::new(0.0, 0.0, SIDEBAR_W, win_h);
    let header = RectF::new(SIDEBAR_W, 0.0, win_w - SIDEBAR_W, HEADER_H);
    if !layout_only {
        c.fill_rect(sidebar, BG_SIDEBAR);
        c.fill_rect(RectF::new(SIDEBAR_W - 1.0, 0.0, 1.0, win_h), BORDER_HAIRLINE);
        c.fill_rect(header, BG_CANVAS);
        c.draw_hline(SIDEBAR_W + CONTENT_PAD_X, win_w - CONTENT_RIGHT_RESERVE, HEADER_H - 1.0, BORDER_HAIRLINE);
    }
    // Drag areas (inserted before buttons so buttons always override)
    hits.push(HitRegion {
        rect: header,
        id: HitId::DragArea,
        clickable: false,
    });
    hits.push(HitRegion {
        rect: sidebar,
        id: HitId::DragArea,
        clickable: false,
    });

    // Brand avatar card + title + version badge
    let avatar = RectF::new(16.0, 18.0, 44.0, 44.0);
    if !layout_only {
        c.fill_rounded_rect_shadow(avatar, 11.0, 4.0, 1.5, SHADOW_COLOR);
        c.fill_rounded_rect_vgrad(avatar, 11.0, WHITE, Color::rgb(248, 250, 253));
        c.stroke_rounded_rect(avatar, 11.0, 1.0, BORDER_HAIRLINE);
        if let Some(img) = &cat_previews[0] {
            c.blit_image_fit(img, avatar, 3.0, 10.0);
        } else {
            draw_cat_placeholder(c, snap.skin, avatar.x + avatar.w * 0.5, avatar.y + avatar.h * 0.54, 34.0);
        }
    }
    texts.push(TextItem {
        rect: RectF::new(68.0, 20.0, 124.0, 22.0),
        text: snap.t("DeskMew · 桌边喵", "DeskMew").to_string(),
        font: FontKind::SectionTitle,
        color: INK_PRIMARY,
        align_h: TextAlignH::Left,
        align_v: TextAlignV::Center,
    });
    let brand_sub = if snap.is_chinese {
        format!("{} · 原 CatCursor", snap.version_label)
    } else {
        format!("DeskMew · {}", snap.version_label)
    };
    texts.push(TextItem {
        rect: RectF::new(68.0, 43.0, 124.0, 18.0),
        text: brand_sub,
        font: FontKind::Badge,
        color: INK_MUTED,
        align_h: TextAlignH::Left,
        align_v: TextAlignV::Center,
    });

    // 4 Navigation buttons
    let nav_labels = [
        snap.t("外观与装扮", "Appearance"),
        snap.t("性格与手感", "Behavior"),
        snap.t("互动与系统", "System"),
        snap.t("玩法与关于", "Play & About"),
    ];
    for (i, label) in nav_labels.iter().enumerate() {
        let nr = RectF::new(13.0, 92.0 + i as f32 * 44.0, SIDEBAR_W - 26.0, 38.0);
        let active = active_tab == i;
        let is_hover = hover == Some(HitId::NavTab(i));
        if !layout_only {
            if active {
                c.fill_rounded_rect_shadow(nr, 9.0, 4.0, 1.5, SHADOW_COLOR);
                c.fill_rounded_rect(nr, 9.0, WHITE);
                c.stroke_rounded_rect(nr, 9.0, 1.0, Color::rgb(224, 228, 236));
                c.fill_rounded_rect(RectF::new(nr.x + 4.5, nr.y + 10.0, 3.0, nr.h - 20.0), 1.5, ACCENT_AMBER);
            } else if is_hover {
                c.fill_rounded_rect(nr, 9.0, Color::rgb(248, 249, 252));
            }
            let icon_bg = if active { WHITE } else if is_hover { Color::rgb(248, 249, 252) } else { BG_SIDEBAR };
            let icon_col = if active { INK_PRIMARY } else { INK_SECONDARY };
            draw_nav_icon(c, i, nr.x + 22.0, nr.y + nr.h * 0.5, 15.0, icon_col, icon_bg);
        }
        texts.push(TextItem {
            rect: RectF::new(nr.x + 38.0, nr.y, nr.w - 44.0, nr.h),
            text: (*label).to_string(),
            font: if active { FontKind::BodyBold } else { FontKind::Body },
            color: if active { INK_PRIMARY } else { INK_SECONDARY },
            align_h: TextAlignH::Left,
            align_v: TextAlignV::Center,
        });
        hits.push(HitRegion {
            rect: nr,
            id: HitId::NavTab(i),
            clickable: true,
        });
    }

    // Bottom active cat status card
    let st = RectF::new(13.0, win_h - 78.0, SIDEBAR_W - 26.0, 62.0);
    let st_hover = hover == Some(HitId::StatusCard);
    if !layout_only {
        c.fill_rounded_rect_shadow(st, 11.0, 4.0, 1.5, SHADOW_SOFT);
        c.fill_rounded_rect(st, 11.0, if st_hover { WHITE } else { Color::rgb(250, 251, 253) });
        c.stroke_rounded_rect(st, 11.0, 1.0, if st_hover { Color::rgb(206, 211, 222) } else { BORDER_HAIRLINE });
        let dot_col = if snap.paused { INK_MUTED } else { ACCENT_GREEN };
        c.fill_circle(st.x + 17.0, st.y + 20.0, 6.8, Color::rgba(dot_col.r, dot_col.g, dot_col.b, 48));
        c.fill_circle(st.x + 17.0, st.y + 20.0, 3.8, dot_col);
    }
    let primary_name = snap.display_name_for_slot(0);
    let partner_name = snap.display_name_for_slot(1);
    let cat_title = if snap.dual_cat_enabled {
        format!("{primary_name} & {partner_name}")
    } else {
        format!(
            "{primary_name} · {}",
            skin_short_name(snap.skin, snap.is_chinese)
        )
    };
    let cat_sub = if snap.paused {
        snap.t("已暂时隐藏 · 点击唤出", "Hidden · Click to show")
    } else if snap.in_self_play {
        snap.t("专注待机中 · 点击召回", "Solo standby · Click to wake")
    } else if snap.in_corner_shoo {
        snap.t("角落打盹中 · 点击召回", "Corner nap · Click to wake")
    } else {
        snap.t("桌面陪伴中 · 点击隐藏", "Active · Click to hide")
    };
    texts.push(TextItem {
        rect: RectF::new(st.x + 29.0, st.y + 10.0, st.w - 37.0, 20.0),
        text: cat_title,
        font: FontKind::BodyBold,
        color: INK_PRIMARY,
        align_h: TextAlignH::Left,
        align_v: TextAlignV::Center,
    });
    texts.push(TextItem {
        rect: RectF::new(st.x + 13.0, st.y + 33.0, st.w - 22.0, 19.0),
        text: cat_sub.to_string(),
        font: FontKind::Caption,
        color: INK_MUTED,
        align_h: TextAlignH::Left,
        align_v: TextAlignV::Center,
    });
    hits.push(HitRegion {
        rect: st,
        id: HitId::StatusCard,
        clickable: true,
    });

    // Right Header Title & Subtitle
    let (h_title, h_sub) = match active_tab {
        0 => (
            snap.t("外观与装扮", "Appearance & Dress Up"),
            snap.t(
                "切换内置 3D 小猫、佩戴立体配饰、选择猫窝与缩放体型",
                "Switch 3D cats, wear live accessories, customize beds & scale",
            ),
        ),
        1 => (
            snap.t("性格与手感", "Personality & Behavior"),
            snap.t(
                "设置双猫模式、主猫与搭子性格，以及跟随物理与休息习惯",
                "Tune dual-cat mode, personalities, follow feel & rest habits",
            ),
        ),
        2 => (
            snap.t("互动与系统", "Interactions & System"),
            snap.t(
                "鼠标穿透、打字拍爪、微气候氛围、全屏隐身与开机自启",
                "Click-through, typing paws, ambient weather & system options",
            ),
        ),
        _ => (
            snap.t("玩法与关于", "Play & About"),
            snap.t(
                "收集 20 项桌面彩蛋图鉴、查看快捷互动手势与版本信息",
                "Collect all 20 Easter eggs, view quick gestures & version info",
            ),
        ),
    };
    let close_r = RectF::new(win_w - 44.0, 12.0, 30.0, 30.0);
    let min_r = RectF::new(close_r.x - 36.0, 12.0, 30.0, 30.0);

    texts.push(TextItem {
        rect: RectF::new(SIDEBAR_W + CONTENT_PAD_X, 15.0, (min_r.x - SIDEBAR_W - CONTENT_PAD_X - 12.0).max(80.0), 26.0),
        text: h_title.to_string(),
        font: FontKind::PageTitle,
        color: INK_PRIMARY,
        align_h: TextAlignH::Left,
        align_v: TextAlignV::Center,
    });
    texts.push(TextItem {
        rect: RectF::new(SIDEBAR_W + CONTENT_PAD_X, 45.0, (win_w - SIDEBAR_W - CONTENT_PAD_X - 24.0).max(120.0), 20.0),
        text: h_sub.to_string(),
        font: FontKind::Caption,
        color: INK_MUTED,
        align_h: TextAlignH::Left,
        align_v: TextAlignV::Center,
    });

    // Top-right 1:1 square Minimize & Close caption buttons
    if !layout_only {
        if pressed == Some(HitId::BtnMinimize) {
            c.fill_rounded_rect(min_r, 7.5, Color::rgb(222, 226, 234));
        } else if hover == Some(HitId::BtnMinimize) {
            c.fill_rounded_rect(min_r, 7.5, SURFACE_HOVER);
        }
        let m_col = if hover == Some(HitId::BtnMinimize) { INK_PRIMARY } else { INK_SECONDARY };
        c.draw_line(min_r.x + 10.2, min_r.y + 15.0, min_r.x + 19.8, min_r.y + 15.0, 1.4, m_col);

        let close_bg = if pressed == Some(HitId::BtnClose) {
            Some(CLOSE_PRESS)
        } else if hover == Some(HitId::BtnClose) {
            Some(CLOSE_HOVER)
        } else {
            None
        };
        if let Some(bg) = close_bg {
            c.fill_rounded_rect(close_r, 7.5, bg);
        }
        let c_col = if close_bg.is_some() { WHITE } else { INK_SECONDARY };
        let ccx = close_r.x + 15.0;
        let ccy = close_r.y + 15.0;
        c.draw_line(ccx - 4.3, ccy - 4.3, ccx + 4.3, ccy + 4.3, 1.4, c_col);
        c.draw_line(ccx + 4.3, ccy - 4.3, ccx - 4.3, ccy + 4.3, 1.4, c_col);
    }
    hits.push(HitRegion {
        rect: min_r,
        id: HitId::BtnMinimize,
        clickable: true,
    });
    hits.push(HitRegion {
        rect: close_r,
        id: HitId::BtnClose,
        clickable: true,
    });
}

// =============================================================================
// Shared UI Component Helpers
// =============================================================================

fn begin_card(
    c: &mut Canvas<'_>,
    r: RectF,
    title: &str,
    hint: Option<&str>,
    layout_only: bool,
    texts: &mut Vec<TextItem>,
) {
    if !layout_only {
        c.fill_card(r, 14.0, CARD_BG, CARD_BORDER, 1.0);
    }
    texts.push(TextItem {
        rect: RectF::new(r.x + 16.0, r.y + 11.0, if hint.is_some() { r.w * 0.44 - 16.0 } else { r.w - 32.0 }, 22.0),
        text: title.to_string(),
        font: FontKind::SectionTitle,
        color: INK_PRIMARY,
        align_h: TextAlignH::Left,
        align_v: TextAlignV::Center,
    });
    if let Some(h) = hint {
        texts.push(TextItem {
            rect: RectF::new(r.x + r.w * 0.44 + 4.0, r.y + 11.0, r.w * 0.56 - 20.0, 22.0),
            text: h.to_string(),
            font: FontKind::Caption,
            color: INK_MUTED,
            align_h: TextAlignH::Right,
            align_v: TextAlignV::Center,
        });
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BtnTone {
    Outline,
    AccentSoft,
    DangerSoft,
}

#[allow(clippy::too_many_arguments)]
fn draw_button(
    c: &mut Canvas<'_>,
    r: RectF,
    label: &str,
    tone: BtnTone,
    enabled: bool,
    id: HitId,
    hover: Option<HitId>,
    pressed: Option<HitId>,
    leading_icon: Option<u8>, // 1=treat, 2=laser, 3=yarn, 4=fish
    layout_only: bool,
    hits: &mut Vec<HitRegion>,
    texts: &mut Vec<TextItem>,
) {
    let is_h = enabled && hover == Some(id);
    let is_p = enabled && pressed == Some(id);
    let (fill, border, fg) = if !enabled {
        (Color::rgb(245, 246, 249), Color::rgb(232, 235, 242), Color::rgb(168, 174, 186))
    } else {
        match tone {
            BtnTone::AccentSoft => (
                if is_h { ACCENT_AMBER_HOVER } else { ACCENT_AMBER_SOFT },
                ACCENT_AMBER_BORDER,
                ACCENT_AMBER_DARK,
            ),
            BtnTone::DangerSoft => (
                if is_h { ACCENT_RED_HOVER } else { ACCENT_RED_SOFT },
                ACCENT_RED_BORDER,
                ACCENT_RED,
            ),
            BtnTone::Outline => (
                if is_p { SURFACE_SUBTLE } else if is_h { Color::rgb(249, 250, 252) } else { WHITE },
                if is_h { Color::rgb(198, 204, 216) } else { CARD_BORDER },
                INK_PRIMARY,
            ),
        }
    };
    if !layout_only {
        c.fill_rounded_rect(r, 8.5, fill);
        c.stroke_rounded_rect(r, 8.5, 1.0, border);
        if let Some(kind) = leading_icon {
            let ix = r.x + 18.0;
            let iy = r.y + r.h * 0.5;
            match kind {
                1 => draw_treat_icon(c, ix, iy, 8.0, fg),
                2 => draw_laser_icon(c, ix, iy, 8.0),
                3 => draw_yarn_icon(c, ix, iy, 8.5, fg),
                4 => draw_fish_icon(c, ix, iy, 8.0, if enabled { ACCENT_AMBER } else { fg }, fill),
                5 => draw_pencil_icon(c, ix - 2.0, iy, 6.5, fg),
                _ => {}
            }
        }
    }
    let text_x = if leading_icon.is_some() { r.x + 28.0 } else { r.x + 6.0 };
    let text_w = (r.right() - 6.0 - text_x).max(10.0);
    texts.push(TextItem {
        rect: RectF::new(text_x, r.y, text_w, r.h),
        text: label.to_string(),
        font: if matches!(tone, BtnTone::Outline) { FontKind::Body } else { FontKind::BodyBold },
        color: fg,
        align_h: TextAlignH::Center,
        align_v: TextAlignV::Center,
    });
    if enabled {
        hits.push(HitRegion {
            rect: r,
            id,
            clickable: true,
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_toggle_row(
    c: &mut Canvas<'_>,
    card_x: f32,
    row_y: f32,
    card_w: f32,
    draw_divider: bool,
    title: &str,
    desc: &str,
    checked: bool,
    id: HitId,
    layout_only: bool,
    hits: &mut Vec<HitRegion>,
    texts: &mut Vec<TextItem>,
) {
    let pad = 16.0;
    let sw = RectF::new(card_x + card_w - 58.0, row_y + 11.0, 42.0, 24.0);
    texts.push(TextItem {
        rect: RectF::new(card_x + pad, row_y + 2.0, card_w - 86.0, 20.0),
        text: title.to_string(),
        font: FontKind::BodyBold,
        color: INK_PRIMARY,
        align_h: TextAlignH::Left,
        align_v: TextAlignV::Center,
    });
    texts.push(TextItem {
        rect: RectF::new(card_x + pad, row_y + 23.0, card_w - 86.0, 19.0),
        text: desc.to_string(),
        font: FontKind::Caption,
        color: INK_MUTED,
        align_h: TextAlignH::Left,
        align_v: TextAlignV::Center,
    });
    if !layout_only {
        let track = if checked { ACCENT_INK } else { Color::rgb(214, 218, 228) };
        c.fill_rounded_rect(sw, sw.h * 0.5, track);
        let knob_d = sw.h - 6.0;
        let kx = if checked { sw.right() - knob_d * 0.5 - 3.0 } else { sw.x + knob_d * 0.5 + 3.0 };
        let ky = sw.y + sw.h * 0.5;
        c.fill_circle(kx, ky + 1.0, knob_d * 0.5, Color::rgba(0, 0, 0, 32));
        c.fill_circle(kx, ky, knob_d * 0.5, WHITE);
        if draw_divider {
            c.draw_hline(card_x + pad, card_x + card_w - pad, row_y + 49.0, ROW_DIVIDER);
        }
    }
    hits.push(HitRegion {
        rect: RectF::new(sw.x - 6.0, sw.y - 6.0, sw.w + 12.0, sw.h + 12.0),
        id,
        clickable: true,
    });
}

#[allow(clippy::too_many_arguments)]
fn draw_segmented_bar(
    c: &mut Canvas<'_>,
    r: RectF,
    items: &[(&str, HitId)],
    selected_idx: Option<usize>,
    hover: Option<HitId>,
    layout_only: bool,
    hits: &mut Vec<HitRegion>,
    texts: &mut Vec<TextItem>,
) {
    if !layout_only {
        c.fill_rounded_rect(r, 9.0, SURFACE_SUBTLE);
        c.stroke_rounded_rect(r, 9.0, 1.0, Color::rgb(232, 235, 242));
    }
    if items.is_empty() {
        return;
    }
    let pad = 3.0;
    let seg_w = (r.w - pad * 2.0) / items.len() as f32;
    let seg_h = r.h - pad * 2.0;
    for (i, (label, id)) in items.iter().enumerate() {
        let sr = RectF::new(r.x + pad + i as f32 * seg_w, r.y + pad, seg_w, seg_h);
        let sel = selected_idx == Some(i);
        let is_h = hover == Some(*id);
        if !layout_only {
            if sel {
                c.fill_rounded_rect_shadow(sr, 7.0, 2.5, 1.0, SHADOW_COLOR);
                c.fill_rounded_rect(sr, 7.0, WHITE);
                c.stroke_rounded_rect(sr, 7.0, 1.0, BORDER_HAIRLINE);
            } else if is_h {
                c.fill_rounded_rect(RectF::new(sr.x + 1.0, sr.y + 1.0, sr.w - 2.0, sr.h - 2.0), 6.5, Color::rgb(248, 249, 252));
            }
        }
        texts.push(TextItem {
            rect: RectF::new(sr.x + 2.0, sr.y, sr.w - 4.0, sr.h),
            text: (*label).to_string(),
            font: if sel { FontKind::CaptionBold } else { FontKind::Caption },
            color: if sel { INK_PRIMARY } else { INK_SECONDARY },
            align_h: TextAlignH::Center,
            align_v: TextAlignV::Center,
        });
        hits.push(HitRegion {
            rect: sr,
            id: *id,
            clickable: true,
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_personality_row(
    c: &mut Canvas<'_>,
    r: RectF,
    title: &str,
    badge: Option<&str>,
    desc: &str,
    selected: bool,
    id: HitId,
    hover: Option<HitId>,
    layout_only: bool,
    hits: &mut Vec<HitRegion>,
    texts: &mut Vec<TextItem>,
) {
    let is_h = hover == Some(id);
    if !layout_only {
        let fill = if selected {
            SURFACE_SUBTLE
        } else if is_h {
            Color::rgb(248, 249, 252)
        } else {
            CARD_BG
        };
        c.fill_rounded_rect(r, 9.0, fill);
        if selected {
            c.stroke_rounded_rect(r, 9.0, 1.4, ACCENT_INK);
        }
        let rcx = r.x + 20.0;
        let rcy = r.y + r.h * 0.5;
        if selected {
            c.fill_circle(rcx, rcy, 7.2, ACCENT_INK);
            c.fill_circle(rcx, rcy, 2.7, WHITE);
        } else {
            c.stroke_circle(rcx, rcy, 7.0, 1.4, Color::rgb(198, 204, 216));
        }
    }
    texts.push(TextItem {
        rect: RectF::new(r.x + 36.0, r.y, 82.0, r.h),
        text: title.to_string(),
        font: FontKind::BodyBold,
        color: INK_PRIMARY,
        align_h: TextAlignH::Left,
        align_v: TextAlignV::Center,
    });
    let mut desc_x = r.x + 122.0;
    if let Some(b) = badge {
        let br = RectF::new(r.x + 104.0, r.y + (r.h - 18.0) * 0.5, 36.0, 18.0);
        if !layout_only {
            c.fill_rounded_rect(br, 9.0, ACCENT_AMBER_SOFT);
        }
        texts.push(TextItem {
            rect: br,
            text: b.to_string(),
            font: FontKind::Badge,
            color: ACCENT_AMBER,
            align_h: TextAlignH::Center,
            align_v: TextAlignV::Center,
        });
        desc_x = br.right() + 10.0;
    }
    texts.push(TextItem {
        rect: RectF::new(desc_x, r.y, (r.right() - 12.0 - desc_x).max(40.0), r.h),
        text: desc.to_string(),
        font: FontKind::Caption,
        color: INK_MUTED,
        align_h: TextAlignH::Left,
        align_v: TextAlignV::Center,
    });
    hits.push(HitRegion {
        rect: r,
        id,
        clickable: true,
    });
}

// =============================================================================
// Tab 0: Appearance & Dress Up
// =============================================================================

#[allow(clippy::too_many_arguments)]
fn build_appearance_tab(
    c: &mut Canvas<'_>,
    snap: &SettingsSnapshot,
    cat_previews: &[Option<CachedImage>; 2],
    bed_thumbs: &[Option<CachedImage>; 4],
    x: f32,
    mut y: f32,
    w: f32,
    hover: Option<HitId>,
    pressed: Option<HitId>,
    acc_unlock_hint: Option<&str>,
    bed_unlock_hint: Option<&str>,
    layout_only: bool,
    hits: &mut Vec<HitRegion>,
    texts: &mut Vec<TextItem>,
    slider_rect: &mut Option<RectF>,
) -> f32 {
    let pad = 16.0;
    let gap = 12.0;

    // Card 0: Fish Treat Balance + 4 quick toys
    let fish_card = RectF::new(x, y, w, 158.0);
    begin_card(
        c,
        fish_card,
        snap.t("小鱼干与逗猫互动", "Fish Treats & Play"),
        Some(snap.t("敲键盘 40 次 +1 · 摸头呼噜 +2 · 新彩蛋 +3", "40 keys +1 · Purr +2 · New egg +3")),
        layout_only,
        texts,
    );
    if !layout_only {
        draw_fish_icon(c, x + pad + 10.0, y + 53.0, 9.0, ACCENT_AMBER, CARD_BG);
    }
    texts.push(TextItem {
        rect: RectF::new(x + pad + 26.0, y + 40.0, w - pad * 2.0 - 26.0, 26.0),
        text: format!("{}{}", snap.t("小鱼干: ", "Fish Treats: "), snap.fish_count),
        font: FontKind::Brand,
        color: INK_PRIMARY,
        align_h: TextAlignH::Left,
        align_v: TextAlignV::Center,
    });
    let btn_gap = 10.0;
    let bw = (w - pad * 2.0 - btn_gap) * 0.5;
    let treat_can = snap.treat_active || (!snap.paused && snap.fish_count >= TREAT_STICK_COST);
    draw_button(
        c,
        RectF::new(x + pad, y + 72.0, bw, 34.0),
        if snap.treat_active {
            snap.t("收起猫条", "Put Away Treat")
        } else {
            snap.t("喂猫条 (2 鱼干)", "Feed Treat (2 fish)")
        },
        if snap.treat_active { BtnTone::Outline } else { BtnTone::AccentSoft },
        treat_can,
        HitId::BtnTreat,
        hover,
        pressed,
        Some(1),
        layout_only,
        hits,
        texts,
    );
    draw_button(
        c,
        RectF::new(x + pad + bw + btn_gap, y + 72.0, bw, 34.0),
        if snap.laser_active {
            snap.t("关闭激光笔", "Stop Laser")
        } else {
            snap.t("激光笔", "Laser Pointer")
        },
        if snap.laser_active { BtnTone::DangerSoft } else { BtnTone::Outline },
        snap.laser_active || !snap.paused,
        HitId::BtnLaser,
        hover,
        pressed,
        Some(2),
        layout_only,
        hits,
        texts,
    );
    draw_button(
        c,
        RectF::new(x + pad, y + 113.0, bw, 34.0),
        if snap.yarn_active {
            snap.t("收起毛线球", "Put Away Yarn")
        } else {
            snap.t("毛线球", "Yarn Ball")
        },
        if snap.yarn_active { BtnTone::DangerSoft } else { BtnTone::Outline },
        snap.yarn_active || !snap.paused,
        HitId::BtnYarn,
        hover,
        pressed,
        Some(3),
        layout_only,
        hits,
        texts,
    );
    draw_button(
        c,
        RectF::new(x + pad + bw + btn_gap, y + 113.0, bw, 34.0),
        if snap.fish_tug_active {
            snap.t("收起大鱼干", "Put Away Fish")
        } else {
            snap.t("扔大鱼干", "Golden Fish")
        },
        if snap.fish_tug_active { BtnTone::DangerSoft } else { BtnTone::Outline },
        snap.fish_tug_active || !snap.paused,
        HitId::BtnFishTug,
        hover,
        pressed,
        Some(4),
        layout_only,
        hits,
        texts,
    );
    y += fish_card.h + 14.0;

    // Card 1: 3D Live Sculpt Showcase + Custom Cat Nickname Editor
    let edit_slot = snap.effective_editing_slot();
    let cat_card_h = if snap.dual_cat_enabled { 330.0 } else { 292.0 };
    let cat_card = RectF::new(x, y, w, cat_card_h);
    begin_card(
        c,
        cat_card,
        snap.t("3D 实时雕塑预览 · 内置双猫", "Live 3D Cats"),
        Some(snap.t("点击卡片切换品种 · 下方可为主子改大名", "Click to switch breed · Rename below")),
        layout_only,
        texts,
    );
    let primary_name = snap.display_name_for_slot(0);
    let partner_name = snap.display_name_for_slot(1);
    let stage_top_y = if snap.dual_cat_enabled {
        let p_lbl = if snap.is_chinese {
            format!("编辑主猫 · {primary_name}")
        } else {
            format!("Primary · {primary_name}")
        };
        let s_lbl = if snap.is_chinese {
            format!("编辑搭子 · {partner_name}")
        } else {
            format!("Partner · {partner_name}")
        };
        draw_segmented_bar(
            c,
            RectF::new(x + pad, y + 40.0, w - pad * 2.0, 30.0),
            &[
                (p_lbl.as_str(), HitId::EditSlot(0)),
                (s_lbl.as_str(), HitId::EditSlot(1)),
            ],
            Some(edit_slot),
            hover,
            layout_only,
            hits,
            texts,
        );
        y + 80.0
    } else {
        y + 42.0
    };

    let selected_skin = snap.active_skin_for_slot(edit_slot);
    let inner_w = (w - pad * 2.0 - gap) * 0.5;
    let breeds = [
        (
            CatSkin::Siamese,
            snap.t("暹罗猫", "Siamese"),
            snap.t("娇小瘦脸 · 冰蓝眼", "Petite · Ice-Blue Eyes"),
            Color::rgb(250, 246, 239),
            Color::rgb(241, 234, 222),
        ),
        (
            CatSkin::SmokyTabby,
            snap.t("黑烟狸花", "Smoky Tabby"),
            snap.t("圆润胖脸 · 柠檬绿眼", "Chubby · Green Eyes"),
            Color::rgb(243, 245, 249),
            Color::rgb(231, 236, 243),
        ),
    ];
    for (i, (skin, title, sub, bg_top, bg_bot)) in breeds.iter().enumerate() {
        let cr = RectF::new(x + pad + i as f32 * (inner_w + gap), stage_top_y, inner_w, 160.0);
        let sel = selected_skin == *skin;
        let is_h = hover == Some(HitId::SelectBreed(*skin));
        let stage = RectF::new(cr.x + 6.0, cr.y + 6.0, cr.w - 12.0, cr.h - 56.0);
        if !layout_only {
            c.fill_rounded_rect(cr, 12.0, WHITE);
            c.fill_rounded_rect_vgrad(stage, 9.0, *bg_top, *bg_bot);
            // Blit matching live 3D preview when available (never show the wrong breed!)
            let preview_opt = if sel {
                cat_previews[edit_slot].as_ref()
            } else {
                None
            };
            if let Some(img) = preview_opt {
                c.blit_image_fit(img, stage, 6.0, 9.0);
            } else {
                draw_cat_placeholder(c, *skin, stage.x + stage.w * 0.5, stage.y + stage.h * 0.54, 78.0);
            }
            // Top-right check badge
            let bcx = stage.right() - 18.0;
            let bcy = stage.y + 18.0;
            if sel {
                c.fill_circle(bcx, bcy, 10.0, ACCENT_INK);
                draw_check_icon(c, bcx, bcy, 9.0, 1.8, WHITE);
            } else {
                c.fill_circle(bcx, bcy, 9.5, Color::rgba(255, 255, 255, 160));
                c.stroke_circle(bcx, bcy, 9.5, 1.2, Color::rgb(206, 211, 222));
            }
            let b_col = if sel { ACCENT_INK } else if is_h { Color::rgb(198, 204, 216) } else { CARD_BORDER };
            c.stroke_rounded_rect(cr, 12.0, if sel { 1.8 } else { 1.0 }, b_col);
        }
        let info_y = stage.bottom() + 6.0;
        if sel {
            let tag_r = RectF::new(cr.right() - 56.0, info_y + 1.0, 46.0, 18.0);
            if !layout_only {
                c.fill_rounded_rect(tag_r, 9.0, ACCENT_AMBER_SOFT);
            }
            texts.push(TextItem {
                rect: tag_r,
                text: snap.t("陪伴中", "Active").to_string(),
                font: FontKind::Badge,
                color: ACCENT_AMBER,
                align_h: TextAlignH::Center,
                align_v: TextAlignV::Center,
            });
        }
        texts.push(TextItem {
            rect: RectF::new(cr.x + 12.0, info_y, cr.w - if sel { 72.0 } else { 24.0 }, 20.0),
            text: (*title).to_string(),
            font: FontKind::SectionTitle,
            color: INK_PRIMARY,
            align_h: TextAlignH::Left,
            align_v: TextAlignV::Center,
        });
        texts.push(TextItem {
            rect: RectF::new(cr.x + 12.0, info_y + 21.0, cr.w - 24.0, 18.0),
            text: (*sub).to_string(),
            font: FontKind::Caption,
            color: INK_MUTED,
            align_h: TextAlignH::Left,
            align_v: TextAlignV::Center,
        });
        hits.push(HitRegion {
            rect: cr,
            id: HitId::SelectBreed(*skin),
            clickable: true,
        });
    }

    // Custom Cat Nickname Editor Row (directly under the breed showcase)
    let name_sep_y = stage_top_y + 168.0;
    if !layout_only {
        c.draw_hline(x + pad, x + w - pad, name_sep_y, ROW_DIVIDER);
    }
    let current_name = snap.display_name_for_slot(edit_slot);
    let row1_y = name_sep_y + 8.0;
    texts.push(TextItem {
        rect: RectF::new(x + pad, row1_y, 72.0, 28.0),
        text: snap.t("主子昵称", "Cat Name").to_string(),
        font: FontKind::BodyBold,
        color: INK_PRIMARY,
        align_h: TextAlignH::Left,
        align_v: TextAlignV::Center,
    });
    let cur_pill = RectF::new(x + pad + 74.0, row1_y + 2.0, 140.0, 24.0);
    if !layout_only {
        c.fill_rounded_rect(cur_pill, 12.0, ACCENT_AMBER_SOFT);
        c.stroke_rounded_rect(cur_pill, 12.0, 1.0, ACCENT_AMBER_BORDER);
    }
    texts.push(TextItem {
        rect: RectF::new(cur_pill.x + 8.0, cur_pill.y, cur_pill.w - 16.0, cur_pill.h),
        text: current_name.clone(),
        font: FontKind::CaptionBold,
        color: ACCENT_AMBER_DARK,
        align_h: TextAlignH::Center,
        align_v: TextAlignV::Center,
    });
    draw_button(
        c,
        RectF::new(x + w - pad - 118.0, row1_y, 118.0, 28.0),
        snap.t("自定义输入", "Custom Name"),
        BtnTone::Outline,
        true,
        HitId::BtnCustomCatName,
        hover,
        pressed,
        Some(5),
        layout_only,
        hits,
        texts,
    );

    let row2_y = row1_y + 34.0;
    let pill_gap = 8.0;
    let pill_w = (w - pad * 2.0 - pill_gap * (QUICK_CAT_NAMES.len() - 1) as f32)
        / QUICK_CAT_NAMES.len() as f32;
    for (i, preset) in QUICK_CAT_NAMES.iter().enumerate() {
        let pr = RectF::new(x + pad + i as f32 * (pill_w + pill_gap), row2_y, pill_w, 24.0);
        let sel = current_name == *preset;
        let is_h = hover == Some(HitId::SelectPresetName(i));
        if !layout_only {
            let fill = if sel {
                ACCENT_INK
            } else if is_h {
                SURFACE_HOVER
            } else {
                SURFACE_SUBTLE
            };
            let border = if sel {
                ACCENT_INK
            } else if is_h {
                Color::rgb(206, 211, 222)
            } else {
                Color::rgb(232, 235, 242)
            };
            c.fill_rounded_rect(pr, 12.0, fill);
            c.stroke_rounded_rect(pr, 12.0, 1.0, border);
        }
        texts.push(TextItem {
            rect: RectF::new(pr.x + 4.0, pr.y, pr.w - 8.0, pr.h),
            text: (*preset).to_string(),
            font: if sel { FontKind::CaptionBold } else { FontKind::Caption },
            color: if sel { WHITE } else { INK_SECONDARY },
            align_h: TextAlignH::Center,
            align_v: TextAlignV::Center,
        });
        hits.push(HitRegion {
            rect: pr,
            id: HitId::SelectPresetName(i),
            clickable: true,
        });
    }
    y += cat_card.h + 14.0;

    // Card 2: 11-item 3D Accessories Grid (4 columns x 3 rows, auto-sized)
    let accs = CatAccessory::all();
    let acc_rows = (accs.len() + 3) / 4;
    let default_acc_hint = snap.t("一次解锁双猫共享 · 选中实时佩戴", "Unlocked once, shared by both cats");
    let acc_hint = acc_unlock_hint.unwrap_or(default_acc_hint);
    let acc_card_h = 42.0 + acc_rows as f32 * 64.0 + 8.0;
    let acc_card = RectF::new(x, y, w, acc_card_h);
    begin_card(c, acc_card, snap.t("3D 配饰换装", "3D Accessories"), Some(acc_hint), layout_only, texts);

    let sel_acc = snap.active_accessory_for_slot(edit_slot);
    let p_gap = 10.0;
    let chip_w = (w - pad * 2.0 - p_gap * 3.0) * 0.25;
    for (i, acc) in accs.iter().enumerate() {
        let col = i % 4;
        let row = i / 4;
        let cr = RectF::new(x + pad + col as f32 * (chip_w + p_gap), y + 42.0 + row as f32 * 64.0, chip_w, 56.0);
        let unlocked = snap.is_accessory_unlocked(*acc);
        let price = accessory_price(*acc);
        let selected = sel_acc == *acc;
        let is_h = hover == Some(HitId::SelectAccessory(*acc));

        if !layout_only {
            let fill = if selected {
                ACCENT_INK
            } else if is_h {
                SURFACE_HOVER
            } else if !unlocked {
                SURFACE_LOCKED
            } else {
                SURFACE_SUBTLE
            };
            let border = if selected {
                ACCENT_INK
            } else if is_h {
                Color::rgb(206, 211, 222)
            } else if !unlocked {
                BORDER_LOCKED
            } else {
                Color::rgb(234, 237, 243)
            };
            c.fill_rounded_rect(cr, 10.0, fill);
            c.stroke_rounded_rect(cr, 10.0, 1.0, border);
            draw_accessory_icon(c, *acc, cr.x + cr.w * 0.5, cr.y + 19.0, 18.0, selected);
            if !unlocked {
                draw_lock_icon(c, cr.right() - 12.0, cr.y + 12.0, 6.5, INK_LOCKED);
            }
        }
        let label_clean = if unlocked {
            accessory_short_name(*acc, snap.is_chinese).to_string()
        } else {
            format!("{} · {}", accessory_short_name(*acc, snap.is_chinese), price)
        };
        texts.push(TextItem {
            rect: RectF::new(cr.x + 3.0, cr.y + 32.0, cr.w - 6.0, 20.0),
            text: label_clean,
            font: if selected { FontKind::CaptionBold } else { FontKind::Caption },
            color: if selected { WHITE } else if !unlocked { INK_LOCKED } else { INK_PRIMARY },
            align_h: TextAlignH::Center,
            align_v: TextAlignV::Center,
        });
        hits.push(HitRegion {
            rect: cr,
            id: HitId::SelectAccessory(*acc),
            clickable: true,
        });
    }
    y += acc_card.h + 14.0;

    // Card 3: 3D Cat Bed Baked Thumbnails + Toggle + Layout Switcher (4 beds)
    let bed_hint = bed_unlock_hint.unwrap_or_else(|| snap.t("一次解锁，单/双人间通用", "Unlocked once for both layouts"));
    let bed_card = RectF::new(x, y, w, 246.0);
    begin_card(c, bed_card, snap.t("3D 猫窝与皮肤", "3D Cat Bed & Skins"), Some(bed_hint), layout_only, texts);

    draw_toggle_row(
        c,
        x,
        y + 40.0,
        w,
        true,
        snap.t("显示角落猫窝", "Show Corner Cat Bed"),
        snap.t("拎猫入窝安心打盹，拖动底座换位，右键弹出快捷玩具", "Drop cat inside to nap, drag base to move"),
        snap.cat_bed_enabled,
        HitId::ToggleCatBed,
        layout_only,
        hits,
        texts,
    );

    texts.push(TextItem {
        rect: RectF::new(x + pad, y + 98.0, 140.0, 26.0),
        text: snap.t("猫窝房型", "Bed Layout").to_string(),
        font: FontKind::BodyBold,
        color: INK_PRIMARY,
        align_h: TextAlignH::Left,
        align_v: TextAlignV::Center,
    });
    let bl_idx = UI_BED_LAYOUTS.iter().position(|&l| l == snap.cat_bed_layout).unwrap_or(0);
    draw_segmented_bar(
        c,
        RectF::new(x + w - pad - 246.0, y + 95.0, 246.0, 30.0),
        &[
            (snap.t("自动", "Auto"), HitId::SelectBedLayout(CatBedLayout::Auto)),
            (snap.t("单人间", "Single"), HitId::SelectBedLayout(CatBedLayout::Single)),
            (snap.t("双人间", "Double"), HitId::SelectBedLayout(CatBedLayout::Double)),
        ],
        Some(bl_idx),
        hover,
        layout_only,
        hits,
        texts,
    );

    let b_gap = 10.0;
    let b_chip_w = (w - pad * 2.0 - b_gap * 3.0) * 0.25;
    for (i, skin) in CatBedSkin::ALL.iter().enumerate() {
        let cr = RectF::new(x + pad + i as f32 * (b_chip_w + b_gap), y + 135.0, b_chip_w, 96.0);
        let unlocked = snap.is_bed_skin_unlocked(*skin);
        let selected = snap.cat_bed_skin == *skin;
        let price = skin.price();
        let is_h = hover == Some(HitId::SelectBedSkin(*skin));

        if !layout_only {
            let fill = if selected {
                Color::rgb(255, 248, 232)
            } else if is_h {
                SURFACE_HOVER
            } else if !unlocked {
                SURFACE_LOCKED
            } else {
                SURFACE_SUBTLE
            };
            let border = if selected {
                Color::rgb(234, 179, 64)
            } else if is_h {
                Color::rgb(206, 211, 222)
            } else if !unlocked {
                BORDER_LOCKED
            } else {
                Color::rgb(230, 234, 241)
            };
            c.fill_rounded_rect(cr, 11.0, fill);
            c.stroke_rounded_rect(cr, 11.0, if selected { 1.8 } else { 1.0 }, border);

            let thumb_r = RectF::new(cr.x + 8.0, cr.y + 5.0, cr.w - 16.0, cr.h - 43.0);
            if let Some(img) = &bed_thumbs[i] {
                c.blit_image_fit(img, thumb_r, 0.0, 6.0);
            } else {
                draw_bed_fallback_icon(c, *skin, thumb_r.x + thumb_r.w * 0.5, thumb_r.y + thumb_r.h * 0.55, thumb_r.w);
            }
            if !unlocked {
                draw_lock_icon(c, cr.right() - 12.0, cr.y + 12.0, 6.0, INK_LOCKED);
            }
        }
        texts.push(TextItem {
            rect: RectF::new(cr.x + 4.0, cr.bottom() - 38.0, cr.w - 8.0, 18.0),
            text: bed_short_name(*skin, snap.is_chinese).to_string(),
            font: if selected { FontKind::CaptionBold } else { FontKind::Caption },
            color: if selected { Color::rgb(146, 84, 14) } else { INK_PRIMARY },
            align_h: TextAlignH::Center,
            align_v: TextAlignV::Center,
        });
        let pill_r = RectF::new(cr.x + (cr.w - 58.0) * 0.5, cr.bottom() - 20.0, 58.0, 15.0);
        if !layout_only {
            let p_bg = if selected {
                Color::rgb(250, 224, 152)
            } else if !unlocked {
                Color::rgb(238, 228, 214)
            } else {
                Color::rgb(228, 238, 232)
            };
            c.fill_rounded_rect(pill_r, 7.5, p_bg);
        }
        let badge_txt = if unlocked {
            if price == 0 {
                snap.t("免费", "Free").to_string()
            } else if selected {
                snap.t("使用中", "Active").to_string()
            } else {
                snap.t("已解锁", "Owned").to_string()
            }
        } else {
            format!("{} {}", price, snap.t("鱼干", "fish"))
        };
        let pill_fg = if selected {
            Color::rgb(146, 84, 14)
        } else if !unlocked {
            INK_LOCKED
        } else {
            Color::rgb(42, 118, 76)
        };
        texts.push(TextItem {
            rect: pill_r,
            text: badge_txt,
            font: FontKind::Badge,
            color: pill_fg,
            align_h: TextAlignH::Center,
            align_v: TextAlignV::Center,
        });
        hits.push(HitRegion {
            rect: cr,
            id: HitId::SelectBedSkin(*skin),
            clickable: true,
        });
    }
    y += bed_card.h + 14.0;

    // Card 4: Cat Scale Slider + Preset Buttons (0.62x / 0.78x / 1.00x / 1.25x)
    let size_card = RectF::new(x, y, w, 126.0);
    begin_card(c, size_card, snap.t("小猫体型缩放", "Cat Scale"), None, layout_only, texts);
    let pct_r = RectF::new(x + w - pad - 56.0, y + 10.0, 56.0, 22.0);
    if !layout_only {
        c.fill_rounded_rect(pct_r, 11.0, SURFACE_SUBTLE);
    }
    texts.push(TextItem {
        rect: pct_r,
        text: format!("{}%", (snap.scale * 100.0).round() as i32),
        font: FontKind::CaptionBold,
        color: INK_PRIMARY,
        align_h: TextAlignH::Center,
        align_v: TextAlignV::Center,
    });

    let sr = RectF::new(x + pad, y + 40.0, w - pad * 2.0, 28.0);
    *slider_rect = Some(sr);
    if !layout_only {
        let sp = 10.0;
        let tw = sr.w - sp * 2.0;
        let t = ((snap.scale - MIN_SCALE) / (MAX_SCALE - MIN_SCALE)).clamp(0.0, 1.0);
        let fill_w = tw * t;
        c.fill_rounded_rect(RectF::new(sr.x + sp, sr.y + 11.7, tw, 4.6), 2.3, Color::rgb(224, 228, 236));
        if fill_w > 2.0 {
            c.fill_rounded_rect(RectF::new(sr.x + sp, sr.y + 11.7, fill_w, 4.6), 2.3, ACCENT_INK);
        }
        let kx = sr.x + sp + fill_w;
        let ky = sr.y + sr.h * 0.5;
        let kr = if hover == Some(HitId::ScaleSlider) { 8.4 } else { 7.6 };
        c.fill_circle(kx, ky + 1.5, kr, SHADOW_COLOR);
        c.fill_circle(kx, ky, kr, WHITE);
        c.stroke_circle(kx, ky, kr, 1.5, if hover == Some(HitId::ScaleSlider) { ACCENT_INK } else { Color::rgb(198, 204, 216) });
    }
    hits.push(HitRegion {
        rect: sr,
        id: HitId::ScaleSlider,
        clickable: true,
    });

    let preset_idx = SCALE_PRESETS.iter().position(|&p| (snap.scale - p).abs() < 0.02);
    draw_segmented_bar(
        c,
        RectF::new(x + pad, y + 76.0, w - pad * 2.0, 34.0),
        &[
            (snap.t("迷你 0.62×", "0.62× Mini"), HitId::ScalePreset(0)),
            (snap.t("小号 0.78×", "0.78× Small"), HitId::ScalePreset(1)),
            (snap.t("中号 1.00×", "1.00× Std"), HitId::ScalePreset(2)),
            (snap.t("大号 1.25×", "1.25× Large"), HitId::ScalePreset(3)),
        ],
        preset_idx,
        hover,
        layout_only,
        hits,
        texts,
    );

    y + size_card.h + 12.0
}

// =============================================================================
// Tab 1: Personality & Behavior
// =============================================================================

#[allow(clippy::too_many_arguments)]
fn build_behavior_tab(
    c: &mut Canvas<'_>,
    snap: &SettingsSnapshot,
    x: f32,
    mut y: f32,
    w: f32,
    hover: Option<HitId>,
    pressed: Option<HitId>,
    layout_only: bool,
    hits: &mut Vec<HitRegion>,
    texts: &mut Vec<TextItem>,
) -> f32 {
    let pad = 16.0;

    // Card 0: Dual-cat mode toggle + partner skin picker
    let dual_h = if snap.dual_cat_enabled { 142.0 } else { 98.0 };
    let dual_card = RectF::new(x, y, w, dual_h);
    begin_card(
        c,
        dual_card,
        snap.t("双猫同屏陪伴", "Dual-Cat Companion"),
        Some(snap.t("两只独立活猫，支持各自性格与配饰", "Two independent cats with separate traits")),
        layout_only,
        texts,
    );
    draw_toggle_row(
        c,
        x,
        y + 40.0,
        w,
        false,
        snap.t("开启第二只独立小猫", "Enable Second Independent Cat"),
        snap.t("两只猫各自独立互动、拎上窗沿或并排贴贴", "Independent drag, perch & cozy play"),
        snap.dual_cat_enabled,
        HitId::ToggleDualCat,
        layout_only,
        hits,
        texts,
    );
    if snap.dual_cat_enabled {
        let ps_idx = match snap.partner_skin {
            None => 0,
            Some(CatSkin::Siamese) => 1,
            Some(CatSkin::SmokyTabby) => 2,
        };
        draw_segmented_bar(
            c,
            RectF::new(x + pad, y + 96.0, w - pad * 2.0, 32.0),
            &[
                (snap.t("搭子：自动配对", "Auto-Pair"), HitId::PartnerSkinSeg(None)),
                (snap.t("搭子：暹罗猫", "Siamese"), HitId::PartnerSkinSeg(Some(CatSkin::Siamese))),
                (snap.t("搭子：黑烟狸花", "Smoky Tabby"), HitId::PartnerSkinSeg(Some(CatSkin::SmokyTabby))),
            ],
            Some(ps_idx),
            hover,
            layout_only,
            hits,
            texts,
        );
    }
    y += dual_card.h + 14.0;

    // Card 1: Primary Cat 5 Personalities
    let p1_card = RectF::new(x, y, w, 282.0);
    begin_card(
        c,
        p1_card,
        snap.t("主猫性格预设", "Primary Cat Personality"),
        Some(snap.t("决定跟随积极性与互动脾气", "Controls follow mood & reactions")),
        layout_only,
        texts,
    );
    for (i, p) in UI_PERSONALITIES.iter().enumerate() {
        let (title, badge, desc) = personality_copy(*p, snap.is_chinese);
        draw_personality_row(
            c,
            RectF::new(x + 12.0, y + 40.0 + i as f32 * 46.0, w - 24.0, 42.0),
            title,
            badge,
            desc,
            snap.personality == *p,
            HitId::PrimaryPersonality(*p),
            hover,
            layout_only,
            hits,
            texts,
        );
    }
    y += p1_card.h + 14.0;

    // Card 2: Partner Cat 5 Personalities (+ Auto contrast option)
    let p2_card = RectF::new(x, y, w, 328.0);
    begin_card(
        c,
        p2_card,
        snap.t("搭子猫性格预设", "Partner Cat Personality"),
        Some(snap.t("默认自动反差配对，也可手动指定", "Auto contrast pairing or manual pick")),
        layout_only,
        texts,
    );
    let auto_r = RectF::new(x + 12.0, y + 40.0, w - 24.0, 42.0);
    draw_personality_row(
        c,
        auto_r,
        snap.t("自动反差", "Auto Contrast"),
        Some(snap.t("推荐", "Auto")),
        snap.t("活泼主猫自动配佛系懒猫，安静主猫自动配粘人搭子", "Pairs lively cats with lazy ones and vice versa"),
        snap.partner_personality.is_none(),
        HitId::PartnerPersonalityAuto,
        hover,
        layout_only,
        hits,
        texts,
    );
    for (i, p) in UI_PERSONALITIES.iter().enumerate() {
        let (title, _, desc) = personality_copy(*p, snap.is_chinese);
        draw_personality_row(
            c,
            RectF::new(x + 12.0, y + 86.0 + i as f32 * 46.0, w - 24.0, 42.0),
            title,
            None,
            desc,
            snap.partner_personality == Some(*p),
            HitId::PartnerPersonality(*p),
            hover,
            layout_only,
            hits,
            texts,
        );
    }
    y += p2_card.h + 14.0;

    // Card 3: Follow Physics
    let follow_card = RectF::new(x, y, w, 94.0);
    begin_card(
        c,
        follow_card,
        snap.t("跟随手感", "Follow Physics"),
        Some(snap.t("只影响移动速度与跟手距离", "Tunes movement speed & distance only")),
        layout_only,
        texts,
    );
    let f_idx = UI_FOLLOW_MODES.iter().position(|&m| m == snap.follow_mode).unwrap_or(0);
    draw_segmented_bar(
        c,
        RectF::new(x + pad, y + 44.0, w - pad * 2.0, 34.0),
        &[
            (snap.t("逗毛线球", "Yarn Play"), HitId::FollowModeSeg(FollowMode::YarnChase)),
            (snap.t("敏捷扑抓", "Snappy"), HitId::FollowModeSeg(FollowMode::Snappy)),
            (snap.t("慵懒漫步", "Lazy Stroll"), HitId::FollowModeSeg(FollowMode::Chase)),
            (snap.t("零延迟紧跟", "Instant"), HitId::FollowModeSeg(FollowMode::InstantLock)),
        ],
        Some(f_idx),
        hover,
        layout_only,
        hits,
        texts,
    );
    y += follow_card.h + 14.0;

    // Card 4: Rest, Perch, Shoo & Fatigue
    let habit_card = RectF::new(x, y, w, 246.0);
    begin_card(c, habit_card, snap.t("休息、窗沿与体力", "Rest, Perch & Stamina"), None, layout_only, texts);
    draw_toggle_row(
        c,
        x,
        y + 42.0,
        w,
        true,
        snap.t("自主休息与窗沿落脚", "Perch on Taskbar / Window Edge"),
        snap.t("闲置时安静趴到任务栏或窗口顶栏边沿看你工作", "Rests calmly on edges when idle"),
        snap.window_perch_enabled,
        HitId::ToggleWindowPerch,
        layout_only,
        hits,
        texts,
    );
    draw_toggle_row(
        c,
        x,
        y + 96.0,
        w,
        true,
        snap.t("点击小猫驱赶去右下角睡觉", "Click Cat to Shoo to Corner"),
        snap.t("挡字时点一下走开；拖到任务栏进入专注待机", "Click sends it away; drag to taskbar for standby"),
        snap.shoo_enabled,
        HitId::ToggleShoo,
        layout_only,
        hits,
        texts,
    );
    draw_toggle_row(
        c,
        x,
        y + 150.0,
        w,
        false,
        snap.t("跑步疲劳喘气机制", "Running Stamina & Panting"),
        snap.t("连续狂奔会原地趴平喘气，轻抚两下提前回血", "Pants after sprinting; pet gently to recover"),
        snap.fatigue_enabled,
        HitId::ToggleFatigue,
        layout_only,
        hits,
        texts,
    );
    let standby_txt = if snap.in_self_play {
        snap.t("解除专注待机 · 召回小猫", "Exit Solo Standby · Call Cat Back")
    } else if snap.in_corner_shoo {
        snap.t("召回小猫 · 离开角落", "Call Cat Back from Corner")
    } else {
        snap.t("进入专注待机 · 角落打盹", "Solo Standby · Corner Nap")
    };
    draw_button(
        c,
        RectF::new(x + pad, y + 200.0, w - pad * 2.0, 34.0),
        standby_txt,
        if snap.in_self_play || snap.in_corner_shoo { BtnTone::AccentSoft } else { BtnTone::Outline },
        true,
        HitId::BtnStandbyOrShoo,
        hover,
        pressed,
        None,
        layout_only,
        hits,
        texts,
    );

    y + habit_card.h + 12.0
}

// =============================================================================
// Tab 2: Interactions & System
// =============================================================================

#[allow(clippy::too_many_arguments)]
fn build_system_tab(
    c: &mut Canvas<'_>,
    snap: &SettingsSnapshot,
    x: f32,
    mut y: f32,
    w: f32,
    hover: Option<HitId>,
    pressed: Option<HitId>,
    layout_only: bool,
    hits: &mut Vec<HitRegion>,
    texts: &mut Vec<TextItem>,
) -> f32 {
    let pad = 16.0;

    // Card 0 (DeskMew 2.0): Pomodoro Focus Companion & Afternoon Sunbeam
    let focus_sun_card = RectF::new(x, y, w, 206.0);
    begin_card(
        c,
        focus_sun_card,
        snap.t("陪我专注与午后阳光", "Focus Buddy & Sunbeam"),
        Some(snap.t("DeskMew 2.0 温柔桌面陪伴", "DeskMew 2.0 cozy companionship")),
        layout_only,
        texts,
    );

    // Focus status & action buttons
    let focus_title = snap.t("番茄钟伴工（陪我专注）", "Pomodoro Focus Companion");
    let focus_desc = if snap.focus_active {
        if snap.is_chinese {
            format!("专注伴工中 · 剩余 {} 分钟", snap.focus_remaining_mins)
        } else {
            format!("Focusing together · {} min left", snap.focus_remaining_mins)
        }
    } else {
        snap.t(
            "戴上学霸眼镜安静伴工，完成本轮撒花庆祝",
            "Puts on scholar glasses and celebrates when finished",
        )
        .to_string()
    };
    texts.push(TextItem {
        rect: RectF::new(x + pad, y + 42.0, w - pad * 2.0 - 186.0, 20.0),
        text: focus_title.to_string(),
        font: FontKind::BodyBold,
        color: INK_PRIMARY,
        align_h: TextAlignH::Left,
        align_v: TextAlignV::Center,
    });
    texts.push(TextItem {
        rect: RectF::new(x + pad, y + 63.0, w - pad * 2.0 - 186.0, 19.0),
        text: focus_desc,
        font: FontKind::Caption,
        color: if snap.focus_active { ACCENT_AMBER_DARK } else { INK_MUTED },
        align_h: TextAlignH::Left,
        align_v: TextAlignV::Center,
    });
    if snap.focus_active {
        draw_button(
            c,
            RectF::new(x + w - pad - 132.0, y + 47.0, 132.0, 32.0),
            snap.t("提前结束专注", "Stop Focus"),
            BtnTone::DangerSoft,
            true,
            HitId::BtnStopFocus,
            hover,
            pressed,
            None,
            layout_only,
            hits,
            texts,
        );
    } else {
        let fb_w = 82.0;
        let fb_gap = 8.0;
        draw_button(
            c,
            RectF::new(x + w - pad - fb_w * 2.0 - fb_gap, y + 47.0, fb_w, 32.0),
            snap.t("25 分钟", "25 min"),
            BtnTone::AccentSoft,
            true,
            HitId::BtnFocus25,
            hover,
            pressed,
            None,
            layout_only,
            hits,
            texts,
        );
        draw_button(
            c,
            RectF::new(x + w - pad - fb_w, y + 47.0, fb_w, 32.0),
            snap.t("45 分钟", "45 min"),
            BtnTone::Outline,
            true,
            HitId::BtnFocus45,
            hover,
            pressed,
            None,
            layout_only,
            hits,
            texts,
        );
    }

    if !layout_only {
        c.draw_hline(x + pad, x + w - pad, y + 90.0, ROW_DIVIDER);
    }

    draw_toggle_row(
        c,
        x,
        y + 98.0,
        w,
        false,
        snap.t("午后阳光光斑 · 白天自动偶发", "Afternoon Sunbeam · Auto Daytime"),
        snap.t(
            "白天偶发一束斜照暖阳，小猫会慢慢走进去翻肚皮打盹",
            "Warm slanted sunbeam appears by day for belly-up naps",
        ),
        snap.sunbeam_auto_enabled,
        HitId::ToggleSunbeamAuto,
        layout_only,
        hits,
        texts,
    );
    draw_button(
        c,
        RectF::new(x + pad, y + 156.0, w - pad * 2.0, 34.0),
        if snap.sunbeam_active {
            snap.t("收起阳光光斑", "Put Away Sunbeam")
        } else {
            snap.t("洒一束阳光", "Summon a Sunbeam")
        },
        if snap.sunbeam_active { BtnTone::DangerSoft } else { BtnTone::AccentSoft },
        true,
        HitId::BtnToggleSunbeamNow,
        hover,
        pressed,
        None,
        layout_only,
        hits,
        texts,
    );
    y += focus_sun_card.h + 14.0;

    // Card 1 (DeskMew 2.0): Local AI Co-Pilot & Positive Companion Mood
    let ai_mood_card = RectF::new(x, y, w, 246.0);
    let ai_status_raw = snap.ai_status_label.trim();
    let ai_status_text = if ai_status_raw.is_empty() {
        snap.t("当前状态：空闲", "Status: Idle").to_string()
    } else if snap.is_chinese {
        format!("当前状态：{ai_status_raw}")
    } else {
        format!("Status: {ai_status_raw}")
    };
    begin_card(
        c,
        ai_mood_card,
        snap.t("本机 AI 工作搭子与陪伴心情", "Local AI Co-Pilot & Mood"),
        Some(&ai_status_text),
        layout_only,
        texts,
    );

    draw_toggle_row(
        c,
        x,
        y + 42.0,
        w,
        false,
        snap.t("启用本机 AI 感知（零隐私纯本地）", "Enable Local AI Awareness (100% Local)"),
        snap.t(
            "仅读取本机工具运行态，不采集任何代码/对话内容",
            "Reads local tool status only; zero code or chat inspection",
        ),
        snap.ai_monitor_enabled,
        HitId::ToggleAiMonitor,
        layout_only,
        hits,
        texts,
    );

    let ai_gap = 8.0;
    let ai_btn_w = (w - pad * 2.0 - ai_gap * 3.0) * 0.25;
    let ai_previews: [(&str, u8); 4] = [
        (snap.t("思考", "Thinking"), 1),
        (snap.t("代敲代码", "Coding"), 2),
        (snap.t("完工蹦跶", "Done"), 3),
        (snap.t("卡审批", "Approval"), 4),
    ];
    for (i, (label, code)) in ai_previews.iter().enumerate() {
        draw_button(
            c,
            RectF::new(x + pad + i as f32 * (ai_btn_w + ai_gap), y + 96.0, ai_btn_w, 30.0),
            label,
            BtnTone::Outline,
            true,
            HitId::BtnPreviewAi(*code),
            hover,
            pressed,
            None,
            layout_only,
            hits,
            texts,
        );
    }

    if !layout_only {
        c.draw_hline(x + pad, x + w - pad, y + 136.0, ROW_DIVIDER);
    }

    // Positive-only companion mood meter (zero punishing copy!)
    let aff = snap.mood_affection.clamp(0.0, 1.0);
    let comf = snap.mood_comfort.clamp(0.0, 1.0);
    let aff_pct = (aff * 100.0).round() as u32;
    let comf_pct = (comf * 100.0).round() as u32;
    let avg_mood = (aff + comf) * 0.5;
    let mood_tier = if avg_mood >= 0.85 {
        snap.t("心情极佳", "Overjoyed")
    } else if avg_mood >= 0.65 {
        snap.t("舒心惬意", "Cozy & Happy")
    } else if avg_mood >= 0.40 {
        snap.t("悠闲放松", "Relaxed")
    } else {
        snap.t("安静小憩", "Quiet Rest")
    };
    let mood_box = RectF::new(x + pad, y + 146.0, w - pad * 2.0, 84.0);
    if !layout_only {
        c.fill_rounded_rect(mood_box, 10.0, ACCENT_ROSE_SOFT);
        c.stroke_rounded_rect(mood_box, 10.0, 1.0, ACCENT_ROSE_BORDER);
        draw_heart_icon(c, mood_box.x + 18.0, mood_box.y + 18.0, 6.2, ACCENT_ROSE);
    }
    let mood_summary = if snap.is_chinese {
        format!("{mood_tier} · 亲密 {aff_pct}% · 舒适 {comf_pct}%")
    } else {
        format!("{mood_tier} · Affection {aff_pct}% · Comfort {comf_pct}%")
    };
    texts.push(TextItem {
        rect: RectF::new(mood_box.x + 30.0, mood_box.y + 7.0, mood_box.w - 42.0, 22.0),
        text: mood_summary,
        font: FontKind::BodyBold,
        color: Color::rgb(138, 42, 74),
        align_h: TextAlignH::Left,
        align_v: TextAlignV::Center,
    });

    let bar_x = mood_box.x + 68.0;
    let bar_w = (mood_box.w - 118.0).max(60.0);
    // Affection bar
    texts.push(TextItem {
        rect: RectF::new(mood_box.x + 12.0, mood_box.y + 34.0, 52.0, 18.0),
        text: snap.t("亲密度", "Bond").to_string(),
        font: FontKind::Caption,
        color: INK_SECONDARY,
        align_h: TextAlignH::Left,
        align_v: TextAlignV::Center,
    });
    if !layout_only {
        c.fill_rounded_rect(RectF::new(bar_x, mood_box.y + 40.0, bar_w, 6.0), 3.0, Color::rgb(248, 224, 232));
        if bar_w * aff > 2.0 {
            c.fill_rounded_rect(RectF::new(bar_x, mood_box.y + 40.0, bar_w * aff, 6.0), 3.0, ACCENT_ROSE);
        }
    }
    texts.push(TextItem {
        rect: RectF::new(bar_x + bar_w + 6.0, mood_box.y + 34.0, 38.0, 18.0),
        text: format!("{aff_pct}%"),
        font: FontKind::CaptionBold,
        color: ACCENT_ROSE,
        align_h: TextAlignH::Right,
        align_v: TextAlignV::Center,
    });

    // Comfort bar
    texts.push(TextItem {
        rect: RectF::new(mood_box.x + 12.0, mood_box.y + 56.0, 52.0, 18.0),
        text: snap.t("舒适度", "Cozy").to_string(),
        font: FontKind::Caption,
        color: INK_SECONDARY,
        align_h: TextAlignH::Left,
        align_v: TextAlignV::Center,
    });
    if !layout_only {
        c.fill_rounded_rect(RectF::new(bar_x, mood_box.y + 62.0, bar_w, 6.0), 3.0, Color::rgb(250, 232, 206));
        if bar_w * comf > 2.0 {
            c.fill_rounded_rect(RectF::new(bar_x, mood_box.y + 62.0, bar_w * comf, 6.0), 3.0, ACCENT_AMBER);
        }
    }
    texts.push(TextItem {
        rect: RectF::new(bar_x + bar_w + 6.0, mood_box.y + 56.0, 38.0, 18.0),
        text: format!("{comf_pct}%"),
        font: FontKind::CaptionBold,
        color: ACCENT_AMBER_DARK,
        align_h: TextAlignH::Right,
        align_v: TextAlignV::Center,
    });
    y += ai_mood_card.h + 14.0;

    // Card 2: Interactions & Ambient Controls
    let inter_card = RectF::new(x, y, w, 526.0);
    begin_card(c, inter_card, snap.t("互动体验与桌面氛围", "Interactions & Ambience"), None, layout_only, texts);

    draw_toggle_row(
        c,
        x,
        y + 42.0,
        w,
        true,
        snap.t("完全鼠标穿透（绝不挡鼠标）", "Full Click-Through"),
        snap.t("不拦截点击与拖拽；跟随、摸头、滚轮等被动互动依然保留", "Never blocks clicks/drags; passive reactions stay active"),
        snap.click_through,
        HitId::ToggleClickThrough,
        layout_only,
        hits,
        texts,
    );
    draw_toggle_row(
        c,
        x,
        y + 96.0,
        w,
        true,
        snap.t("喵叫与呼噜音效", "Meow & Purr Sound Effects"),
        snap.t("默认静音；开启后在呼噜、喵叫与调音量时播放轻柔音效", "Muted by default; plays gentle sounds when enabled"),
        !snap.sound_muted,
        HitId::ToggleSound,
        layout_only,
        hits,
        texts,
    );
    draw_toggle_row(
        c,
        x,
        y + 150.0,
        w,
        true,
        snap.t("全局打字拍爪 (Bongo Paws)", "Keyboard Bongo Paws"),
        snap.t("敲键盘时跟着节奏拍爪，零字符记录、安全无侵入", "Taps paws to typing rhythm (zero keylogging)"),
        snap.keyboard_enabled,
        HitId::ToggleKeyboard,
        layout_only,
        hits,
        texts,
    );
    draw_toggle_row(
        c,
        x,
        y + 204.0,
        w,
        true,
        snap.t("IME 输入法候选框避让", "IME Candidate Avoidance"),
        snap.t("检测到输入法打字位置时自动让开，避免遮挡候选词", "Moves aside automatically when typing with an IME"),
        snap.ime_avoid_enabled,
        HitId::ToggleImeAvoid,
        layout_only,
        hits,
        texts,
    );
    draw_toggle_row(
        c,
        x,
        y + 258.0,
        w,
        true,
        snap.t("听歌律动陪伴", "Music Vibe Companion"),
        snap.t("实时感知系统播放混音节拍与人声（零麦克风权限、零录音），听歌律动、开会乖乖旁听", "Senses system playback rhythm & speech (zero mic/recording)"),
        snap.music_vibe_enabled,
        HitId::ToggleMusicVibe,
        layout_only,
        hits,
        texts,
    );
    draw_toggle_row(
        c,
        x,
        y + 312.0,
        w,
        true,
        snap.t("自动偶发大型彩蛋（默认关闭防办公突袭）", "Auto Big Easter Eggs (Off by Default)"),
        snap.t("贴贴屏幕 / 爬墙翻正 / 抢大鱼干；手动菜单与按钮随时可用", "Manual triggers always remain available"),
        snap.auto_big_eggs_enabled,
        HitId::ToggleAutoBigEggs,
        layout_only,
        hits,
        texts,
    );

    // Night Glow 3-state segmented control
    texts.push(TextItem {
        rect: RectF::new(x + pad, y + 370.0, w - pad * 2.0, 20.0),
        text: snap.t("深夜暖光氛围（猫窝小夜灯 + 柔和台灯轮廓光）", "Cozy Night-Lamp Glow").to_string(),
        font: FontKind::BodyBold,
        color: INK_PRIMARY,
        align_h: TextAlignH::Left,
        align_v: TextAlignV::Center,
    });
    let ng_idx = UI_NIGHT_GLOW_MODES.iter().position(|&m| m == snap.night_glow_mode).unwrap_or(0);
    draw_segmented_bar(
        c,
        RectF::new(x + pad, y + 396.0, w - pad * 2.0, 32.0),
        &[
            (snap.t("自动 (22:00-05:59)", "Auto"), HitId::NightGlowSeg(NightGlowMode::Auto)),
            (snap.t("常开", "Always On"), HitId::NightGlowSeg(NightGlowMode::On)),
            (snap.t("关闭", "Off"), HitId::NightGlowSeg(NightGlowMode::Off)),
        ],
        Some(ng_idx),
        hover,
        layout_only,
        hits,
        texts,
    );
    if !layout_only {
        c.draw_hline(x + pad, x + w - pad, y + 438.0, ROW_DIVIDER);
    }

    // Desktop Micro-Weather 5-state segmented control
    texts.push(TextItem {
        rect: RectF::new(x + pad, y + 448.0, w - pad * 2.0, 20.0),
        text: snap.t("桌面微气候（轻量氛围粒子 · 默认关闭零打扰）", "Desktop Micro-Weather").to_string(),
        font: FontKind::BodyBold,
        color: INK_PRIMARY,
        align_h: TextAlignH::Left,
        align_v: TextAlignV::Center,
    });
    let w_idx = UI_WEATHER_MODES.iter().position(|&m| m == snap.micro_weather_mode).unwrap_or(0);
    draw_segmented_bar(
        c,
        RectF::new(x + pad, y + 474.0, w - pad * 2.0, 32.0),
        &[
            (snap.t("关闭", "Off"), HitId::WeatherSeg(WeatherMode::Off)),
            (snap.t("自动", "Auto"), HitId::WeatherSeg(WeatherMode::Auto)),
            (snap.t("小雨", "Rain"), HitId::WeatherSeg(WeatherMode::Rain)),
            (snap.t("轻雪", "Snow"), HitId::WeatherSeg(WeatherMode::Snow)),
            (snap.t("萤火", "Firefly"), HitId::WeatherSeg(WeatherMode::Firefly)),
        ],
        Some(w_idx),
        hover,
        layout_only,
        hits,
        texts,
    );
    y += inter_card.h + 14.0;

    // Card 1: System & Language
    let sys_card = RectF::new(x, y, w, 250.0);
    begin_card(c, sys_card, snap.t("系统与语言", "System & Language"), None, layout_only, texts);

    draw_toggle_row(
        c,
        x,
        y + 42.0,
        w,
        true,
        snap.t("开机自动启动", "Launch at Windows Startup"),
        snap.t("仅在开启时写入当前用户 Run 启动项；关闭即清理零残留", "Writes HKCU Run key only when enabled"),
        snap.auto_start,
        HitId::ToggleAutoStart,
        layout_only,
        hits,
        texts,
    );
    draw_toggle_row(
        c,
        x,
        y + 96.0,
        w,
        true,
        snap.t("全屏应用 / 视频自动隐身", "Auto-Hide in Fullscreen Apps"),
        snap.t("检测到全屏游戏或视频时悄悄藏起，退出后自动回来", "Automatically hides during fullscreen games or videos"),
        snap.autohide_fullscreen,
        HitId::ToggleAutoHideFullscreen,
        layout_only,
        hits,
        texts,
    );
    draw_toggle_row(
        c,
        x,
        y + 150.0,
        w,
        true,
        snap.t("暂时隐藏小猫", "Pause / Hide Cat"),
        snap.t("保留系统托盘，点击左下角状态卡或此处随时唤出", "Keeps tray icon active for instant wake"),
        snap.paused,
        HitId::TogglePaused,
        layout_only,
        hits,
        texts,
    );
    texts.push(TextItem {
        rect: RectF::new(x + pad, y + 206.0, 200.0, 28.0),
        text: snap.t("界面语言 / Language", "Language / 界面语言").to_string(),
        font: FontKind::BodyBold,
        color: INK_PRIMARY,
        align_h: TextAlignH::Left,
        align_v: TextAlignV::Center,
    });
    draw_segmented_bar(
        c,
        RectF::new(x + w - pad - 196.0, y + 204.0, 196.0, 32.0),
        &[
            ("简体中文", HitId::LangSeg(true)),
            ("English", HitId::LangSeg(false)),
        ],
        Some(if snap.is_chinese { 0 } else { 1 }),
        hover,
        layout_only,
        hits,
        texts,
    );

    y + sys_card.h + 12.0
}

// =============================================================================
// Tab 3: Discovery Log (2x8), Gesture Guide & About
// =============================================================================

#[allow(clippy::too_many_arguments)]
fn build_play_about_tab(
    c: &mut Canvas<'_>,
    snap: &SettingsSnapshot,
    cat_previews: &[Option<CachedImage>; 2],
    x: f32,
    mut y: f32,
    w: f32,
    hover: Option<HitId>,
    pressed: Option<HitId>,
    layout_only: bool,
    hits: &mut Vec<HitRegion>,
    texts: &mut Vec<TextItem>,
) -> f32 {
    let pad = 16.0;

    // Card 0: 16 / 16 Discovery Log (2x8 grid)
    let egg_gap_x = 10.0;
    let egg_gap_y = 8.0;
    let tile_w = (w - pad * 2.0 - egg_gap_x) * 0.5;
    let tile_h = 58.0;
    let rows = (EggId::ALL.len() + 1) / 2;
    let disc_h = 44.0 + rows as f32 * tile_h + (rows.saturating_sub(1)) as f32 * egg_gap_y + 14.0;
    let disc_card = RectF::new(x, y, w, disc_h);
    let disc_hint = format!(
        "{}{} / {}",
        snap.t("已发现 ", "Discovered "),
        snap.discovered_eggs.count(),
        EggId::TOTAL
    );
    begin_card(
        c,
        disc_card,
        snap.t("桌面彩蛋图鉴", "Discovery Log"),
        Some(&disc_hint),
        layout_only,
        texts,
    );

    for (i, egg) in EggId::ALL.iter().enumerate() {
        let col = i % 2;
        let row = i / 2;
        let tr = RectF::new(
            x + pad + col as f32 * (tile_w + egg_gap_x),
            y + 44.0 + row as f32 * (tile_h + egg_gap_y),
            tile_w,
            tile_h,
        );
        let unlocked = snap.discovered_eggs.is_discovered(*egg);
        if !layout_only {
            let fill = if unlocked { Color::rgb(255, 249, 235) } else { Color::rgb(243, 245, 249) };
            let border = if unlocked { Color::rgb(240, 206, 134) } else { Color::rgb(226, 230, 238) };
            c.fill_rounded_rect(tr, 10.0, fill);
            c.stroke_rounded_rect(tr, 10.0, 1.0, border);

            let b_sz = 34.0;
            let bcx = tr.x + 10.0 + b_sz * 0.5;
            let bcy = tr.y + tr.h * 0.5;
            let (badge_bg, _) = egg_badge_colors(*egg);
            c.fill_circle(bcx, bcy, b_sz * 0.5, if unlocked { badge_bg } else { Color::rgb(230, 233, 240) });
            if unlocked {
                draw_egg_glyph(c, *egg, bcx, bcy, b_sz * 0.42);
            }
        }
        let b_sz = 34.0;
        let tx = tr.x + 10.0 + b_sz + 9.0;
        if unlocked {
            if !layout_only {
                draw_check_icon(c, tr.right() - 16.0, tr.y + 18.0, 9.0, 1.8, ACCENT_GREEN_DARK);
            }
            let title = if snap.is_chinese { egg.title_zh() } else { egg.title_en() };
            texts.push(TextItem {
                rect: RectF::new(tx, tr.y + 8.0, (tr.right() - 28.0 - tx).max(20.0), 20.0),
                text: title.to_string(),
                font: FontKind::BodyBold,
                color: INK_PRIMARY,
                align_h: TextAlignH::Left,
                align_v: TextAlignV::Center,
            });
            texts.push(TextItem {
                rect: RectF::new(tx, tr.y + 29.0, (tr.right() - 10.0 - tx).max(20.0), 20.0),
                text: if snap.is_chinese {
                    egg.comment_zh()
                } else {
                    egg.comment_en()
                }
                .to_string(),
                font: FontKind::Caption,
                color: INK_SECONDARY,
                align_h: TextAlignH::Left,
                align_v: TextAlignV::Center,
            });
        } else {
            texts.push(TextItem {
                rect: RectF::new(tr.x + 10.0, tr.y + (tr.h - b_sz) * 0.5, b_sz, b_sz),
                text: "?".to_string(),
                font: FontKind::SectionTitle,
                color: INK_MUTED,
                align_h: TextAlignH::Center,
                align_v: TextAlignV::Center,
            });
            let pill = RectF::new(tr.right() - 48.0, tr.y + 10.0, 40.0, 17.0);
            if !layout_only {
                c.fill_rounded_rect(pill, 8.5, Color::rgb(232, 235, 242));
                draw_fish_icon(c, pill.right() - 10.0, pill.y + pill.h * 0.5, 4.5, INK_MUTED, Color::rgb(232, 235, 242));
            }
            texts.push(TextItem {
                rect: RectF::new(pill.x + 4.0, pill.y, pill.w - 17.0, pill.h),
                text: "+3".to_string(),
                font: FontKind::Badge,
                color: Color::rgb(118, 126, 142),
                align_h: TextAlignH::Center,
                align_v: TextAlignV::Center,
            });
            texts.push(TextItem {
                rect: RectF::new(tx, tr.y + 8.0, (pill.x - 6.0 - tx).max(20.0), 20.0),
                text: if snap.is_chinese { "？？？" } else { "???" }.to_string(),
                font: FontKind::BodyBold,
                color: Color::rgb(130, 138, 154),
                align_h: TextAlignH::Left,
                align_v: TextAlignV::Center,
            });
            texts.push(TextItem {
                rect: RectF::new(tx, tr.y + 29.0, (tr.right() - 10.0 - tx).max(20.0), 20.0),
                text: if snap.is_chinese {
                    egg.hint_zh()
                } else {
                    egg.hint_en()
                }
                .to_string(),
                font: FontKind::Caption,
                color: INK_MUTED,
                align_h: TextAlignH::Left,
                align_v: TextAlignV::Center,
            });
        }
    }
    y += disc_card.h + 14.0;

    // Card 1: Quick Interaction Gesture Guide
    let guide_items: [(&str, &str); 8] = [
        (snap.t("摸头 / 搓头", "Head Pet"), snap.t("在猫头来回轻抚，呼噜打滚 (+2 鱼干)", "Rub cursor gently on head (+2 fish)")),
        (snap.t("挠下巴", "Chin Scratch"), snap.t("悬停下巴轻挠，眯眼仰头享受", "Hover gently beneath the chin")),
        (snap.t("拎起入窝", "Carry & Bed"), snap.t("按住身体拖向窗沿或角落猫窝", "Drag body onto window rim or bed")),
        (snap.t("滚轮互动", "Scroll Roll"), snap.t("停在猫旁滚动滚轮，触发翻滚", "Scroll wheel beside idle cat")),
        (snap.t("摇晃逗猫", "Shake Dizzy"), snap.t("在附近快速画圈，晕倒蚊香眼", "Circle cursor fast nearby")),
        (snap.t("Ctrl+C / V", "Copy & Paste"), snap.t("横叼小鱼干替你搬运剪贴板", "Carries a mini fish on copy/paste")),
        (snap.t("Esc 键", "Esc Dismiss"), snap.t("快速收起当前逗猫玩具", "Dismisses active laser/yarn/treat")),
        (snap.t("右键托盘", "Tray Menu"), snap.t("随时切换双猫、配饰或唤出面板", "Quick toggle dual cat & settings")),
    ];
    let g_rows = (guide_items.len() + 1) / 2;
    let guide_h = 44.0 + g_rows as f32 * 40.0 + 12.0;
    let guide_card = RectF::new(x, y, w, guide_h);
    begin_card(
        c,
        guide_card,
        snap.t("快捷操作指南", "Quick Gesture Guide"),
        Some(snap.t("单手轻互动，日常零打扰", "Subtle one-hand interactions")),
        layout_only,
        texts,
    );
    let gw = (w - pad * 2.0 - 10.0) * 0.5;
    for (i, (k, d)) in guide_items.iter().enumerate() {
        let col = i % 2;
        let row = i / 2;
        let gr = RectF::new(x + pad + col as f32 * (gw + 10.0), y + 44.0 + row as f32 * 40.0, gw, 34.0);
        if !layout_only {
            c.fill_rounded_rect(gr, 8.0, SURFACE_SUBTLE);
        }
        texts.push(TextItem {
            rect: RectF::new(gr.x + 10.0, gr.y, 82.0, gr.h),
            text: (*k).to_string(),
            font: FontKind::CaptionBold,
            color: INK_PRIMARY,
            align_h: TextAlignH::Left,
            align_v: TextAlignV::Center,
        });
        texts.push(TextItem {
            rect: RectF::new(gr.x + 92.0, gr.y, (gr.w - 100.0).max(20.0), gr.h),
            text: (*d).to_string(),
            font: FontKind::Caption,
            color: INK_MUTED,
            align_h: TextAlignH::Left,
            align_v: TextAlignV::Center,
        });
    }
    y += guide_card.h + 14.0;

    // Card 2: About, Debug Skeleton Toggle & Open Log
    let about_card = RectF::new(x, y, w, 224.0);
    begin_card(c, about_card, snap.t("关于与调试", "About & Debug"), None, layout_only, texts);

    let icon_r = RectF::new(x + pad, y + 44.0, 62.0, 62.0);
    if !layout_only {
        c.fill_rounded_rect_shadow(icon_r, 14.0, 4.0, 1.5, SHADOW_COLOR);
        c.fill_rounded_rect_vgrad(icon_r, 14.0, WHITE, Color::rgb(247, 249, 253));
        c.stroke_rounded_rect(icon_r, 14.0, 1.0, BORDER_HAIRLINE);
        if let Some(img) = &cat_previews[0] {
            c.blit_image_fit(img, icon_r, 5.0, 13.0);
        } else {
            draw_cat_placeholder(c, snap.skin, icon_r.x + icon_r.w * 0.5, icon_r.y + icon_r.h * 0.54, 48.0);
        }
        c.draw_hline(x + pad, x + w - pad, y + 116.0, ROW_DIVIDER);
    }
    let backend = if snap.gpu_active {
        snap.t("GPU 硬件加速", "GPU Accelerated")
    } else {
        snap.t("CPU 渲染回退", "CPU Fallback")
    };
    texts.push(TextItem {
        rect: RectF::new(icon_r.right() + 14.0, y + 48.0, w - pad * 2.0 - 76.0, 24.0),
        text: if snap.is_chinese {
            format!("DeskMew · 桌边喵  {}  ·  {}", snap.version_label, backend)
        } else {
            format!("DeskMew  {}  ·  {}", snap.version_label, backend)
        },
        font: FontKind::Brand,
        color: INK_PRIMARY,
        align_h: TextAlignH::Left,
        align_v: TextAlignV::Center,
    });
    texts.push(TextItem {
        rect: RectF::new(icon_r.right() + 14.0, y + 74.0, w - pad * 2.0 - 76.0, 22.0),
        text: snap.t(
            "原 CatCursor · 纯 Rust + wgpu DX12 零拷贝引擎",
            "Formerly CatCursor · Pure Rust + wgpu DX12 Zero-Copy Engine",
        ).to_string(),
        font: FontKind::Caption,
        color: INK_MUTED,
        align_h: TextAlignH::Left,
        align_v: TextAlignV::Center,
    });
    draw_toggle_row(
        c,
        x,
        y + 122.0,
        w,
        false,
        snap.t("显示 3D 骨骼线框", "Show 3D Skeleton Overlay"),
        snap.t("调试与观赏模式：实时显示 3D 骨架关节点连线", "Visualize live 3D articulated rig joints"),
        snap.show_bones,
        HitId::ToggleShowBones,
        layout_only,
        hits,
        texts,
    );
    let btn_gap = 10.0;
    let btn_w = ((w - pad * 2.0 - btn_gap * 2.0) / 3.0).max(88.0);
    draw_button(
        c,
        RectF::new(x + pad, y + 178.0, btn_w, 34.0),
        snap.t("检查更新", "Check for Updates"),
        BtnTone::AccentSoft,
        true,
        HitId::BtnCheckUpdate,
        hover,
        pressed,
        None,
        layout_only,
        hits,
        texts,
    );
    draw_button(
        c,
        RectF::new(x + pad + btn_w + btn_gap, y + 178.0, btn_w, 34.0),
        snap.t("自定义皮肤目录", "Custom Skins Folder"),
        BtnTone::Outline,
        true,
        HitId::BtnOpenCustomSkinFolder,
        hover,
        pressed,
        None,
        layout_only,
        hits,
        texts,
    );
    draw_button(
        c,
        RectF::new(x + pad + (btn_w + btn_gap) * 2.0, y + 178.0, btn_w, 34.0),
        snap.t("打开运行日志", "Open Log File"),
        BtnTone::Outline,
        true,
        HitId::BtnOpenLogFile,
        hover,
        pressed,
        None,
        layout_only,
        hits,
        texts,
    );

    y + about_card.h + 12.0
}

// =============================================================================
// Localized Display Helpers
// =============================================================================

fn skin_short_name(skin: CatSkin, zh: bool) -> &'static str {
    match skin {
        CatSkin::Siamese => if zh { "暹罗猫" } else { "Siamese" },
        CatSkin::SmokyTabby => if zh { "黑烟狸花" } else { "Smoky Tabby" },
    }
}

fn accessory_short_name(acc: CatAccessory, zh: bool) -> &'static str {
    match acc {
        CatAccessory::None => if zh { "裸猫" } else { "None" },
        CatAccessory::BellCollar => if zh { "红铃铛" } else { "Bell" },
        CatAccessory::Scarf => if zh { "薄荷围巾" } else { "Scarf" },
        CatAccessory::Sunglasses => if zh { "飞行墨镜" } else { "Shades" },
        CatAccessory::PinkBow => if zh { "樱花结" } else { "Bow" },
        CatAccessory::Tangerine => if zh { "小橘子" } else { "Tangerine" },
        CatAccessory::Crown => if zh { "小皇冠" } else { "Crown" },
        CatAccessory::Headphones => if zh { "小耳机" } else { "Headphones" },
        CatAccessory::Glasses => if zh { "小黑框眼镜" } else { "Glasses" },
        CatAccessory::Beret => if zh { "奶油贝雷帽" } else { "Beret" },
        CatAccessory::Hairclip => if zh { "草莓发夹" } else { "Hairclip" },
    }
}

fn bed_short_name(skin: CatBedSkin, zh: bool) -> &'static str {
    match skin {
        CatBedSkin::CloudCushion => if zh { "奶油云朵窝" } else { "Cloud Bed" },
        CatBedSkin::WoodTent => if zh { "暖木小帐篷" } else { "Wood Tent" },
        CatBedSkin::FruitJelly => if zh { "大橘子窝" } else { "Orange Bed" },
        CatBedSkin::CatTree => if zh { "双层猫爬架" } else { "Cat Tree" },
    }
}

fn personality_copy(p: CatPersonality, zh: bool) -> (&'static str, Option<&'static str>, &'static str) {
    match p {
        CatPersonality::Tsundere => (
            if zh { "高冷主子" } else { "Aloof Boss" },
            None,
            if zh { "爱跟不跟，大部分时间懒得理你，摸它还可能被一爪拍开" } else { "Follows on a whim; may swat your cursor away" },
        ),
        CatPersonality::Curious => (
            if zh { "好奇宝宝" } else { "Curious" },
            Some(if zh { "默认" } else { "Def" }),
            if zh { "像真猫一样慢半拍，停稳或逗它才过来，平时安静陪伴" } else { "True-cat pacing: observes first, strolls over gently" },
        ),
        CatPersonality::Clingy => (
            if zh { "热情粘人" } else { "Clingy" },
            None,
            if zh { "最积极追随你的鼠标，轻抚一会就会眯眼打滚呼噜" } else { "Eagerly follows your cursor and purrs quickly" },
        ),
        CatPersonality::Lazy => (
            if zh { "佛系懒猫" } else { "Lazy Loaf" },
            None,
            if zh { "慢吞吞走两步就想趴着睡觉，体力小、跑几秒就喘气" } else { "Strolls slowly, naps fast, and tires quickly" },
        ),
        CatPersonality::Playful => (
            if zh { "跑酷戏精" } else { "Zoomies" },
            None,
            if zh { "精力过剩，偶尔原地疯跑翻滚、突然起跳戏特别多" } else { "Hyperactive zoomies with spontaneous rolls & pounces" },
        ),
    }
}

// =============================================================================
// Win32 Window Procedure & Thread-Local Instance Registry
// =============================================================================

thread_local! {
    static SETTINGS_REGISTRY: RefCell<HashMap<isize, Weak<RefCell<InnerState>>>> =
        RefCell::new(HashMap::new());
    static NAME_DLG_STATE: RefCell<Option<NameDialogState>> = RefCell::new(None);
}

struct NameDialogState {
    owner_hwnd: isize,
    edit_hwnd: isize,
    accepted_text: Option<String>,
    done: bool,
}

unsafe extern "system" fn name_dlg_wnd_proc(
    hwnd: isize,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    match msg {
        WM_COMMAND => {
            let ctrl_id = wparam & 0xFFFF;
            let notify_code = (wparam >> 16) & 0xFFFF;
            if ctrl_id == IDOK && notify_code == 0 {
                let handles = NAME_DLG_STATE.with(|s| {
                    s.borrow()
                        .as_ref()
                        .map(|st| (st.owner_hwnd, st.edit_hwnd))
                });
                if let Some((owner_hwnd, edit_hwnd)) = handles {
                    let mut buf = [0u16; 64];
                    let len = if edit_hwnd != 0 {
                        GetWindowTextW(edit_hwnd, buf.as_mut_ptr(), buf.len() as i32)
                    } else {
                        0
                    };
                    let raw = if len > 0 {
                        String::from_utf16_lossy(&buf[..(len as usize).min(buf.len())])
                    } else {
                        String::new()
                    };
                    NAME_DLG_STATE.with(|s| {
                        if let Some(st) = s.borrow_mut().as_mut() {
                            st.accepted_text = Some(raw);
                            st.done = true;
                        }
                    });
                    if owner_hwnd != 0 {
                        let _ = EnableWindow(owner_hwnd, 1);
                    }
                    let _ = DestroyWindow(hwnd);
                }
                return 0;
            }
            if ctrl_id == IDCANCEL && notify_code == 0 {
                let owner_hwnd = NAME_DLG_STATE.with(|s| {
                    let mut guard = s.borrow_mut();
                    if let Some(st) = guard.as_mut() {
                        st.done = true;
                        st.owner_hwnd
                    } else {
                        0
                    }
                });
                if owner_hwnd != 0 {
                    let _ = EnableWindow(owner_hwnd, 1);
                }
                let _ = DestroyWindow(hwnd);
                return 0;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CLOSE => {
            let owner_hwnd = NAME_DLG_STATE.with(|s| {
                let mut guard = s.borrow_mut();
                if let Some(st) = guard.as_mut() {
                    st.done = true;
                    st.owner_hwnd
                } else {
                    0
                }
            });
            if owner_hwnd != 0 {
                let _ = EnableWindow(owner_hwnd, 1);
            }
            let _ = DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            NAME_DLG_STATE.with(|s| {
                if let Some(st) = s.borrow_mut().as_mut() {
                    st.done = true;
                }
            });
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Shows a minimal native Win32 modal input dialog with an IME-compatible `EDIT` control.
/// Must ONLY be called when no `RefCell` borrow on `InnerState` is held!
fn prompt_custom_cat_name_dialog(
    owner_hwnd: isize,
    current_name: &str,
    is_chinese: bool,
    dpi_scale: f32,
) -> Option<String> {
    let scale = dpi_scale.clamp(1.0, 2.5);
    let dlg_w = (344.0 * scale).round() as i32;
    let dlg_h = (172.0 * scale).round() as i32;
    let pad = (16.0 * scale).round() as i32;
    let inner_w = (dlg_w - pad * 2 - (16.0 * scale).round() as i32).max(160);

    let hinstance = unsafe { GetModuleHandleW(core::ptr::null()) };
    let hcursor = unsafe { LoadCursorW(0, IDC_ARROW_ID as *const u16) };
    let cls = wide_z("DeskMewCustomNameDlg");
    let wc = WndClassExW {
        cb_size: size_of::<WndClassExW>() as u32,
        style: 0,
        lpfn_wnd_proc: Some(name_dlg_wnd_proc),
        cb_cls_extra: 0,
        cb_wnd_extra: 0,
        h_instance: hinstance,
        h_icon: 0,
        h_cursor: hcursor,
        hbr_background: COLOR_BTNFACE_BRUSH,
        lpsz_menu_name: core::ptr::null(),
        lpsz_class_name: cls.as_ptr(),
        h_icon_sm: 0,
    };
    unsafe {
        let _ = RegisterClassExW(&wc);
    }

    let (pos_x, pos_y) = {
        let mut rc = WinRect::default();
        if owner_hwnd != 0 && unsafe { GetWindowRect(owner_hwnd, &mut rc) } != 0 {
            let ox = rc.left + ((rc.right - rc.left) - dlg_w) / 2;
            let oy = rc.top + ((rc.bottom - rc.top) - dlg_h) / 2;
            (ox.max(0), oy.max(0))
        } else {
            let sw = unsafe { GetSystemMetrics(SM_CXSCREEN) };
            let sh = unsafe { GetSystemMetrics(SM_CYSCREEN) };
            (((sw - dlg_w) / 2).max(0), ((sh - dlg_h) / 2).max(0))
        }
    };

    let title = wide_z(if is_chinese {
        "自定义主子昵称"
    } else {
        "Custom Cat Name"
    });
    let dlg_hwnd = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            cls.as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            pos_x,
            pos_y,
            dlg_w,
            dlg_h,
            owner_hwnd,
            0,
            hinstance,
            core::ptr::null_mut(),
        )
    };
    if dlg_hwnd == 0 {
        return None;
    }

    let static_cls = wide_z("STATIC");
    let edit_cls = wide_z("EDIT");
    let btn_cls = wide_z("BUTTON");
    let prompt_lbl = wide_z(if is_chinese {
        "输入新的主子大名（最多 16 字，支持中文输入法）："
    } else {
        "Enter a new nickname (up to 16 characters):"
    });
    let init_text = wide_z(current_name);
    let ok_lbl = wide_z(if is_chinese { "确定" } else { "OK" });
    let cancel_lbl = wide_z(if is_chinese { "取消" } else { "Cancel" });

    let lbl_h = (20.0 * scale).round() as i32;
    let edit_y = pad + lbl_h + (6.0 * scale).round() as i32;
    let edit_h = (28.0 * scale).round() as i32;
    let btn_w = (76.0 * scale).round() as i32;
    let btn_h = (28.0 * scale).round() as i32;
    let btn_gap = (8.0 * scale).round() as i32;
    let btn_y = edit_y + edit_h + (14.0 * scale).round() as i32;

    let lbl_hwnd = unsafe {
        CreateWindowExW(
            0,
            static_cls.as_ptr(),
            prompt_lbl.as_ptr(),
            WS_CHILD | WS_VISIBLE | SS_LEFT,
            pad,
            pad,
            inner_w,
            lbl_h,
            dlg_hwnd,
            0,
            hinstance,
            core::ptr::null_mut(),
        )
    };
    let edit_hwnd = unsafe {
        CreateWindowExW(
            WS_EX_CLIENTEDGE,
            edit_cls.as_ptr(),
            init_text.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL,
            pad,
            edit_y,
            inner_w,
            edit_h,
            dlg_hwnd,
            100,
            hinstance,
            core::ptr::null_mut(),
        )
    };
    let ok_hwnd = unsafe {
        CreateWindowExW(
            0,
            btn_cls.as_ptr(),
            ok_lbl.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_DEFPUSHBUTTON,
            pad + inner_w - btn_w * 2 - btn_gap,
            btn_y,
            btn_w,
            btn_h,
            dlg_hwnd,
            IDOK as isize,
            hinstance,
            core::ptr::null_mut(),
        )
    };
    let cancel_hwnd = unsafe {
        CreateWindowExW(
            0,
            btn_cls.as_ptr(),
            cancel_lbl.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON,
            pad + inner_w - btn_w,
            btn_y,
            btn_w,
            btn_h,
            dlg_hwnd,
            IDCANCEL as isize,
            hinstance,
            core::ptr::null_mut(),
        )
    };

    let hfont = create_cleartype_font(
        "Microsoft YaHei UI",
        -((9.5 * 96.0 / 72.0) * scale).round().max(11.0) as i32,
        FW_NORMAL,
    );
    unsafe {
        if hfont != 0 {
            for ctrl in [lbl_hwnd, edit_hwnd, ok_hwnd, cancel_hwnd] {
                if ctrl != 0 {
                    let _ = SendMessageW(ctrl, WM_SETFONT, hfont as usize, 1);
                }
            }
        }
        if edit_hwnd != 0 {
            let _ = SendMessageW(edit_hwnd, EM_SETLIMITTEXT, 16, 0);
            let _ = SendMessageW(edit_hwnd, EM_SETSEL, 0, -1);
        }
    }

    NAME_DLG_STATE.with(|s| {
        *s.borrow_mut() = Some(NameDialogState {
            owner_hwnd,
            edit_hwnd,
            accepted_text: None,
            done: false,
        });
    });

    unsafe {
        if owner_hwnd != 0 {
            let _ = EnableWindow(owner_hwnd, 0);
        }
        let _ = ShowWindow(dlg_hwnd, SW_SHOWNORMAL);
        let _ = SetForegroundWindow(dlg_hwnd);
        if edit_hwnd != 0 {
            let _ = SetFocus(edit_hwnd);
        }

        let mut msg = WinMsg::default();
        loop {
            let running = NAME_DLG_STATE.with(|s| s.borrow().as_ref().map(|st| !st.done).unwrap_or(false));
            if !running || IsWindow(dlg_hwnd) == 0 {
                break;
            }
            let r = GetMessageW(&mut msg, 0, 0, 0);
            if r <= 0 {
                if r == 0 {
                    PostQuitMessage(msg.wparam as i32);
                }
                break;
            }
            if IsDialogMessageW(dlg_hwnd, &msg) == 0 {
                let _ = TranslateMessage(&msg);
                let _ = DispatchMessageW(&msg);
            }
        }

        if owner_hwnd != 0 {
            let _ = EnableWindow(owner_hwnd, 1);
            let _ = SetForegroundWindow(owner_hwnd);
        }
        if IsWindow(dlg_hwnd) != 0 {
            let _ = DestroyWindow(dlg_hwnd);
        }
        if hfont != 0 {
            let _ = DeleteObject(hfont);
        }
    }

    NAME_DLG_STATE.with(|s| s.borrow_mut().take().and_then(|st| st.accepted_text))
}

unsafe extern "system" fn settings_wnd_proc(
    hwnd: isize,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    let weak = SETTINGS_REGISTRY.with(|r| r.borrow().get(&hwnd).cloned());
    let Some(rc) = weak.and_then(|w| w.upgrade()) else {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    };

    match msg {
        WM_ERASEBKGND => 1,
        WM_NCHITTEST => {
            let mut pt = WinPoint {
                x: lparam_x(lparam),
                y: lparam_y(lparam),
            };
            if ScreenToClient(hwnd, &mut pt) != 0 {
                if let Ok(st) = rc.try_borrow() {
                    let lx = pt.x as f32 / st.dpi_scale;
                    let ly = pt.y as f32 / st.dpi_scale;
                    if let Some(hit) = st.hit_test(lx, ly) {
                        if hit.id == HitId::DragArea {
                            return HTCAPTION as isize;
                        }
                    }
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CLOSE => {
            // Hide instead of destroying or exiting the main app!
            if let Ok(mut st) = rc.try_borrow_mut() {
                st.visible = false;
            }
            let _ = ShowWindow(hwnd, SW_HIDE);
            0
        }
        WM_SIZE => {
            if wparam == SIZE_MINIMIZED {
                return 0;
            }
            if let Ok(mut st) = rc.try_borrow_mut() {
                let mut rect = WinRect::default();
                let _ = GetClientRect(hwnd, &mut rect);
                let w = (rect.right - rect.left).max(1) as u32;
                let h = (rect.bottom - rect.top).max(1) as u32;
                st.client_w = w;
                st.client_h = h;
                st.backbuffer = None;
                st.refresh_layout_cache();
            }
            0
        }
        WM_PAINT => {
            let mut ps = PaintStruct::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            if hdc != 0 {
                if let Ok(mut st) = rc.try_borrow_mut() {
                    st.ensure_backbuffer(hdc);
                    st.paint_into_backbuffer();
                    if let Some(ref bb) = st.backbuffer {
                        let _ = BitBlt(hdc, 0, 0, bb.width, bb.height, bb.hdc, 0, 0, SRCCOPY);
                    }
                }
                let _ = EndPaint(hwnd, &ps);
            }
            0
        }
        WM_SETCURSOR => {
            let hit_code = (lparam & 0xFFFF) as u16 as isize;
            if hit_code == HTCLIENT {
                let want_hand = rc
                    .try_borrow()
                    .ok()
                    .and_then(|st| {
                        let h = st.hover?;
                        st.last_hits.iter().find(|r| r.id == h).map(|r| r.clickable)
                    })
                    .unwrap_or(false);
                let cur_id = if want_hand { IDC_HAND_ID } else { IDC_ARROW_ID };
                let hcur = LoadCursorW(0, cur_id as *const u16);
                if hcur != 0 {
                    let _ = SetCursor(hcur);
                }
                return 1;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSEMOVE => {
            if let Ok(mut st) = rc.try_borrow_mut() {
                if !st.tracking_mouse_leave {
                    let mut tme = TrackMouseEventData {
                        cb_size: size_of::<TrackMouseEventData>() as u32,
                        dw_flags: TME_LEAVE,
                        hwnd_track: hwnd,
                        dw_hover_time: 0,
                    };
                    if TrackMouseEvent(&mut tme) != 0 {
                        st.tracking_mouse_leave = true;
                    }
                }
                let lx = lparam_x(lparam) as f32 / st.dpi_scale;
                let ly = lparam_y(lparam) as f32 / st.dpi_scale;
                if st.dragging_slider {
                    st.update_slider_from_x(lx, false);
                } else if st.dragging_scrollbar {
                    st.update_scroll_from_y(ly);
                } else {
                    let next_hover = st.hit_test(lx, ly).map(|r| r.id);
                    if next_hover != st.hover {
                        st.hover = next_hover;
                        st.invalidate_hwnd();
                    }
                }
            }
            0
        }
        WM_MOUSELEAVE => {
            if let Ok(mut st) = rc.try_borrow_mut() {
                st.tracking_mouse_leave = false;
                if st.hover.is_some() || st.pressed.is_some() {
                    st.hover = None;
                    st.pressed = None;
                    st.invalidate_hwnd();
                }
            }
            0
        }
        WM_LBUTTONDOWN => {
            let mut start_drag_window = false;
            let mut need_capture = false;
            if let Ok(mut st) = rc.try_borrow_mut() {
                let lx = lparam_x(lparam) as f32 / st.dpi_scale;
                let ly = lparam_y(lparam) as f32 / st.dpi_scale;
                if let Some(hit) = st.hit_test(lx, ly) {
                    match hit.id {
                        HitId::DragArea => {
                            start_drag_window = true;
                        }
                        HitId::ScaleSlider => {
                            st.dragging_slider = true;
                            st.pressed = Some(HitId::ScaleSlider);
                            need_capture = true;
                            st.update_slider_from_x(lx, false);
                        }
                        HitId::ScrollbarTrack => {
                            st.dragging_scrollbar = true;
                            let grab = st
                                .last_thumb_rect
                                .map(|tr| {
                                    if ly >= tr.y && ly <= tr.bottom() {
                                        ly - tr.y
                                    } else {
                                        tr.h * 0.5
                                    }
                                })
                                .unwrap_or(17.0);
                            st.scrollbar_grab_offset = grab;
                            need_capture = true;
                            st.update_scroll_from_y(ly);
                        }
                        other => {
                            st.pressed = Some(other);
                            st.invalidate_hwnd();
                        }
                    }
                }
            }
            if need_capture {
                let _ = SetCapture(hwnd);
            }
            if start_drag_window {
                let mut pt = WinPoint {
                    x: lparam_x(lparam),
                    y: lparam_y(lparam),
                };
                let _ = ClientToScreen(hwnd, &mut pt);
                let packed = ((pt.x as u16) as usize) | (((pt.y as u16) as usize) << 16);
                if GetCapture() == hwnd {
                    let _ = ReleaseCapture();
                }
                let _ = SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION, packed as isize);
            }
            0
        }
        WM_LBUTTONUP => {
            let mut click_id = None;
            let mut release_cap = false;
            if let Ok(mut st) = rc.try_borrow_mut() {
                let lx = lparam_x(lparam) as f32 / st.dpi_scale;
                let ly = lparam_y(lparam) as f32 / st.dpi_scale;
                if st.dragging_slider {
                    st.dragging_slider = false;
                    st.pressed = None;
                    release_cap = true;
                    st.update_slider_from_x(lx, true);
                } else if st.dragging_scrollbar {
                    st.dragging_scrollbar = false;
                    st.pressed = None;
                    release_cap = true;
                    st.invalidate_hwnd();
                } else {
                    let prev_pressed = st.pressed.take();
                    if let Some(pid) = prev_pressed {
                        if st.hit_test(lx, ly).map(|h| h.id) == Some(pid) {
                            click_id = Some(pid);
                        } else {
                            st.invalidate_hwnd();
                        }
                    }
                }
            }
            if release_cap && GetCapture() == hwnd {
                let _ = ReleaseCapture();
            }
            if let Some(cid) = click_id {
                if cid == HitId::BtnCustomCatName {
                    // Drop RefCell borrow completely before launching the modal Win32 dialog!
                    let prompt_args = rc.try_borrow().ok().map(|st| {
                        let slot = st.snap.effective_editing_slot();
                        let current = st.snap.display_name_for_slot(slot);
                        (st.hwnd, slot, current, st.snap.is_chinese, st.dpi_scale)
                    });
                    if let Some((owner_hwnd, slot, current, is_chinese, dpi_scale)) = prompt_args {
                        if let Some(new_name) = prompt_custom_cat_name_dialog(
                            owner_hwnd,
                            &current,
                            is_chinese,
                            dpi_scale,
                        ) {
                            if let Ok(mut st) = rc.try_borrow_mut() {
                                st.apply_cat_name(slot, new_name);
                            }
                        }
                    }
                } else if let Ok(mut st) = rc.try_borrow_mut() {
                    st.apply_click(cid);
                }
            }
            0
        }
        WM_CAPTURECHANGED => {
            if let Ok(mut st) = rc.try_borrow_mut() {
                st.handle_capture_lost();
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xFFFF) as u16 as i16;
            if let Ok(mut st) = rc.try_borrow_mut() {
                let step = -(delta as f32 / 120.0) * SCROLL_STEP_PX;
                st.scroll_by(step);
            }
            0
        }
        WM_DPICHANGED => {
            let new_dpi = ((wparam & 0xFFFF) as u32).max(96) as f32 / 96.0;
            let clamped = new_dpi.clamp(1.0, 2.5);
            let work = query_monitor_work_area(hwnd);
            let (w, h) = clamp_window_size_to_work_area(
                clamped,
                work.right - work.left,
                work.bottom - work.top,
            );
            let rect_ptr = lparam as *const WinRect;
            let (pos_x, pos_y) = if !rect_ptr.is_null() {
                let r = &*rect_ptr;
                let max_x = (work.right - w).max(work.left);
                let max_y = (work.bottom - h).max(work.top);
                (r.left.clamp(work.left, max_x), r.top.clamp(work.top, max_y))
            } else {
                let work_w = (work.right - work.left).max(480);
                let work_h = (work.bottom - work.top).max(380);
                (
                    work.left + ((work_w - w) / 2).max(0),
                    work.top + ((work_h - h) / 2).max(0),
                )
            };
            if let Ok(mut st) = rc.try_borrow_mut() {
                st.dpi_scale = clamped;
                st.fonts = None;
                st.backbuffer = None;
            }
            // Move/resize outside RefCell borrow so synchronous WM_SIZE updates cleanly.
            let _ = SetWindowPos(hwnd, 0, pos_x, pos_y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
            let mut client_rc = WinRect::default();
            let (cw, ch) = if GetClientRect(hwnd, &mut client_rc) != 0
                && client_rc.right > client_rc.left
                && client_rc.bottom > client_rc.top
            {
                (
                    (client_rc.right - client_rc.left) as u32,
                    (client_rc.bottom - client_rc.top) as u32,
                )
            } else {
                (w as u32, h as u32)
            };
            if let Ok(mut st) = rc.try_borrow_mut() {
                st.client_w = cw;
                st.client_h = ch;
                st.refresh_layout_cache();
                st.invalidate_hwnd();
            }
            0
        }
        WM_DESTROY => {
            SETTINGS_REGISTRY.with(|r| {
                r.borrow_mut().remove(&hwnd);
            });
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// =============================================================================
// Public SettingsWindow Controller
// =============================================================================

/// Borderless high-DPI double-buffered settings window matching CatCursor v1.
pub struct SettingsWindow {
    inner: Rc<RefCell<InnerState>>,
}

impl Default for SettingsWindow {
    fn default() -> Self {
        Self::new(SettingsSnapshot::default())
    }
}

impl SettingsWindow {
    /// Creates an offscreen-only `SettingsWindow` (no Win32 HWND).
    /// Useful for unit tests and headless PNG exports via [`Self::render_to_rgba`].
    pub fn new(initial: SettingsSnapshot) -> Self {
        let mut st = InnerState::new(initial);
        st.refresh_layout_cache();
        Self {
            inner: Rc::new(RefCell::new(st)),
        }
    }

    /// Creates the Win32 borderless rounded settings window (initially hidden).
    /// Call [`Self::show`] to present it cleanly without blocking the cat render loop.
    pub fn create(initial: SettingsSnapshot) -> Result<Self, String> {
        let class_name = wide_z("CatCursorV2Settings");
        let title = wide_z(if initial.is_chinese {
            "DeskMew · 桌边喵 设置"
        } else {
            "DeskMew · Settings"
        });
        let hinstance = unsafe { GetModuleHandleW(core::ptr::null()) };
        let hcursor = unsafe { LoadCursorW(0, IDC_ARROW_ID as *const u16) };

        let wc = WndClassExW {
            cb_size: size_of::<WndClassExW>() as u32,
            style: CS_DROPSHADOW,
            lpfn_wnd_proc: Some(settings_wnd_proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: hinstance,
            h_icon: 0,
            h_cursor: hcursor,
            hbr_background: 0,
            lpsz_menu_name: core::ptr::null(),
            lpsz_class_name: class_name.as_ptr(),
            h_icon_sm: 0,
        };
        unsafe {
            let _ = RegisterClassExW(&wc);
        }

        let w = WINDOW_LOGICAL_W.round() as i32;
        let h = WINDOW_LOGICAL_H.round() as i32;
        let screen_w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        let screen_h = unsafe { GetSystemMetrics(SM_CYSCREEN) };
        let pos_x = ((screen_w - w) / 2).max(0);
        let pos_y = ((screen_h - h) / 2).max(0);

        let inner = Rc::new(RefCell::new(InnerState::new(initial)));
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_APPWINDOW,
                class_name.as_ptr(),
                title.as_ptr(),
                WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU,
                pos_x,
                pos_y,
                w,
                h,
                0,
                0,
                hinstance,
                core::ptr::null_mut(),
            )
        };
        if hwnd == 0 {
            return Err("CreateWindowExW failed for SettingsWindow".to_string());
        }

        SETTINGS_REGISTRY.with(|r| {
            r.borrow_mut().insert(hwnd, Rc::downgrade(&inner));
        });

        let dpi = unsafe { GetDpiForWindow(hwnd) };
        let dpi_scale = if dpi == 0 {
            1.0
        } else {
            (dpi as f32 / 96.0).clamp(1.0, 2.5)
        };
        let work = query_monitor_work_area(hwnd);
        let work_w = (work.right - work.left).max(480);
        let work_h = (work.bottom - work.top).max(380);
        let (scaled_w, scaled_h) = clamp_window_size_to_work_area(dpi_scale, work_w, work_h);
        let s_pos_x = work.left + ((work_w - scaled_w) / 2).max(0);
        let s_pos_y = work.top + ((work_h - scaled_h) / 2).max(0);

        unsafe {
            // Enable Win11 rounded corners & subtle hairline border (graceful no-op on Win10).
            let corner_pref: u32 = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &corner_pref as *const u32 as *const c_void,
                size_of::<u32>() as u32,
            );
            let border_col: u32 = BORDER_HAIRLINE.to_colorref();
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                &border_col as *const u32 as *const c_void,
                size_of::<u32>() as u32,
            );
            let _ = SetWindowPos(
                hwnd,
                0,
                s_pos_x,
                s_pos_y,
                scaled_w,
                scaled_h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }

        let mut client_rc = WinRect::default();
        let (actual_w, actual_h) = if unsafe { GetClientRect(hwnd, &mut client_rc) } != 0
            && client_rc.right > client_rc.left
            && client_rc.bottom > client_rc.top
        {
            (
                (client_rc.right - client_rc.left) as u32,
                (client_rc.bottom - client_rc.top) as u32,
            )
        } else {
            (scaled_w as u32, scaled_h as u32)
        };

        {
            let mut st = inner.borrow_mut();
            st.hwnd = hwnd;
            st.dpi_scale = dpi_scale;
            st.client_w = actual_w;
            st.client_h = actual_h;
            st.refresh_layout_cache();
        }

        Ok(Self { inner })
    }

    /// Raw Win32 HWND (`0` when running headless/offscreen).
    pub fn hwnd(&self) -> isize {
        self.inner.borrow().hwnd
    }

    /// Shows and focuses the settings window (restoring it if minimized).
    pub fn show(&mut self) {
        let hwnd = {
            let mut st = self.inner.borrow_mut();
            st.visible = true;
            st.hwnd
        };
        if hwnd != 0 {
            unsafe {
                if IsIconic(hwnd) != 0 {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                } else {
                    let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
                }
                let _ = SetForegroundWindow(hwnd);
                let _ = InvalidateRect(hwnd, core::ptr::null(), 0);
            }
        }
    }

    /// Hides the settings window via `SW_HIDE` without exiting the application.
    pub fn hide(&mut self) {
        let hwnd = {
            let mut st = self.inner.borrow_mut();
            st.visible = false;
            st.hwnd
        };
        if hwnd != 0 {
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
    }

    /// Returns whether the settings window is currently visible.
    pub fn is_visible(&self) -> bool {
        let st = self.inner.borrow();
        if st.hwnd != 0 {
            unsafe { IsWindowVisible(st.hwnd) != 0 }
        } else {
            st.visible
        }
    }

    /// Toggles visibility between hidden and shown.
    pub fn toggle_visibility(&mut self) {
        if self.is_visible() {
            self.hide();
        } else {
            self.show();
        }
    }

    /// Returns the currently selected navigation tab index (`0..=3`).
    pub fn active_tab(&self) -> usize {
        self.inner.borrow().active_tab
    }

    /// Switches to a navigation tab (`0..=3`) and resets scroll offset to top.
    pub fn set_active_tab(&mut self, tab: usize) {
        self.inner.borrow_mut().set_active_tab(tab);
    }

    /// Returns current logical vertical scroll offset.
    pub fn scroll_y(&self) -> f32 {
        self.inner.borrow().scroll_y
    }

    /// Sets vertical scroll offset (clamped to `[0, max_scroll]`).
    pub fn set_scroll_y(&mut self, y: f32) {
        let mut st = self.inner.borrow_mut();
        st.scroll_y = y.clamp(0.0, st.max_scroll);
        st.refresh_layout_cache();
        st.invalidate_hwnd();
    }

    /// Pushes updated configuration/economy/egg snapshot into the settings UI.
    /// Skips layout recomputation and `InvalidateRect` when nothing changed.
    pub fn sync_snapshot(&mut self, mut snap: SettingsSnapshot) {
        let mut st = self.inner.borrow_mut();
        snap.editing_slot = st.snap.editing_slot;
        if st.snap == snap {
            return;
        }
        st.snap = snap;
        st.refresh_layout_cache();
        st.invalidate_hwnd();
    }

    /// Assigns `ICON_BIG` and `ICON_SMALL` via `WM_SETICON` (takes ownership of both handles).
    pub fn set_window_icons(&mut self, big_raw: isize, small_raw: isize) {
        let (hwnd, old_big, old_small) = {
            let mut st = self.inner.borrow_mut();
            let h = st.hwnd;
            let ob = if big_raw != 0 {
                core::mem::replace(&mut st.big_icon, big_raw)
            } else {
                0
            };
            let os = if small_raw != 0 {
                core::mem::replace(&mut st.small_icon, small_raw)
            } else {
                0
            };
            (h, ob, os)
        };
        if big_raw != 0 && hwnd != 0 {
            unsafe {
                let _ = SendMessageW(hwnd, WM_SETICON, ICON_BIG, big_raw);
            }
        }
        if small_raw != 0 && hwnd != 0 {
            unsafe {
                let _ = SendMessageW(hwnd, WM_SETICON, ICON_SMALL, small_raw);
            }
        }
        if old_big != 0 {
            unsafe {
                let _ = DestroyIcon(old_big);
            }
        }
        if old_small != 0 {
            unsafe {
                let _ = DestroyIcon(old_small);
            }
        }
    }

    /// Updates the live 3D cat preview bitmap for `slot` (`0` = primary, `1` = partner).
    /// Expects premultiplied RGBA pixels (`width * height * 4` bytes).
    pub fn update_cat_preview(&mut self, slot: usize, width: u32, height: u32, premul_rgba: &[u8]) {
        if slot >= 2 {
            return;
        }
        let mut st = self.inner.borrow_mut();
        st.cat_previews[slot] = CachedImage::from_premul(width, height, premul_rgba);
        st.invalidate_hwnd();
    }

    /// Updates the baked 3D thumbnail bitmap for cat bed `skin_idx` (`0..=3`).
    /// Accepts either premultiplied or straight RGBA pixels (`width * height * 4` bytes).
    pub fn update_bed_thumbnail(&mut self, skin_idx: usize, width: u32, height: u32, rgba: &[u8]) {
        if skin_idx >= 4 {
            return;
        }
        let mut st = self.inner.borrow_mut();
        st.bed_thumbs[skin_idx] = CachedImage::from_auto_rgba(width, height, rgba);
        st.invalidate_hwnd();
    }

    /// Drains all user-triggered commands emitted since the last call.
    pub fn drain_commands(&mut self) -> Vec<SettingsCommand> {
        let mut st = self.inner.borrow_mut();
        core::mem::take(&mut st.commands)
    }

    /// Returns logical `(window_width, window_height, content_height)` for `tab_index`.
    pub fn layout_metrics(&self, tab_index: usize) -> (f32, f32, f32) {
        let st = self.inner.borrow();
        let log_w = st.client_w as f32 / st.dpi_scale;
        let log_h = st.client_h as f32 / st.dpi_scale;
        let mut dummy = vec![0u8; 4];
        let mut c = Canvas::new(&mut dummy, 1, 1, 1.0);
        let scene = render_scene(
            &mut c,
            &st.snap,
            &st.cat_previews,
            &st.bed_thumbs,
            tab_index.min(3),
            0.0,
            None,
            None,
            st.acc_unlock_hint.as_deref(),
            st.bed_unlock_hint.as_deref(),
            log_w,
            log_h,
            true,
        );
        (log_w, log_h, scene.content_height)
    }

    /// Renders `tab_index` (`0..=3`) offscreen at scroll offset `0.0` into an opaque RGBA buffer.
    /// Uses the exact same SDF vector + ClearType `Microsoft YaHei UI` pipeline as the live window.
    pub fn render_to_rgba(&self, tab_index: usize) -> (u32, u32, Vec<u8>) {
        self.render_to_rgba_scrolled(tab_index, 0.0)
    }

    /// Renders `tab_index` (`0..=3`) offscreen at an arbitrary logical `scroll_y` offset.
    pub fn render_to_rgba_scrolled(&self, tab_index: usize, scroll_y: f32) -> (u32, u32, Vec<u8>) {
        let st = self.inner.borrow();
        let dpi = st.dpi_scale.clamp(1.0, 2.5);
        let w = st.client_w.max(1);
        let h = st.client_h.max(1);
        let log_w = w as f32 / dpi;
        let log_h = h as f32 / dpi;

        // First compute exact content height so `scroll_y` clamps cleanly.
        let mut dummy = vec![0u8; 4];
        let mut dc = Canvas::new(&mut dummy, 1, 1, 1.0);
        let metrics = render_scene(
            &mut dc,
            &st.snap,
            &st.cat_previews,
            &st.bed_thumbs,
            tab_index.min(3),
            0.0,
            None,
            None,
            st.acc_unlock_hint.as_deref(),
            st.bed_unlock_hint.as_deref(),
            log_w,
            log_h,
            true,
        );
        let max_s = (metrics.content_height - (log_h - HEADER_H).max(1.0)).max(0.0);
        let sy = scroll_y.clamp(0.0, max_s);

        let screen_dc = unsafe { GetDC(0) };
        if screen_dc != 0 {
            if let Some(mut dib) = DibBuffer::new(screen_dc, w, h) {
                let fonts = FontSet::create(dib.hdc, dpi);
                let (dib_w, dib_h) = (dib.width, dib.height);
                let mut canvas = Canvas::new(dib.pixels_mut(), dib_w, dib_h, dpi);
                let scene = render_scene(
                    &mut canvas,
                    &st.snap,
                    &st.cat_previews,
                    &st.bed_thumbs,
                    tab_index.min(3),
                    sy,
                    None,
                    None,
                    st.acc_unlock_hint.as_deref(),
                    st.bed_unlock_hint.as_deref(),
                    log_w,
                    log_h,
                    false,
                );
                let vp_clip = RectF::new(
                    SIDEBAR_W,
                    HEADER_H,
                    (log_w - SIDEBAR_W).max(0.0),
                    (log_h - HEADER_H).max(0.0),
                );
                flush_texts_gdi(dib.hdc, &fonts, &scene.content_texts, Some(vp_clip));
                flush_texts_gdi(dib.hdc, &fonts, &scene.chrome_texts, None);
                let rgba = dib.copy_to_opaque_rgba();
                // Drop `fonts` & `dib` cleanly before releasing screen DC.
                drop(fonts);
                drop(dib);
                unsafe {
                    let _ = ReleaseDC(0, screen_dc);
                }
                return (w, h, rgba);
            }
            unsafe {
                let _ = ReleaseDC(0, screen_dc);
            }
        }

        // Pure-software fallback if GDI DC allocation is unavailable in a restricted sandbox.
        let mut bgra = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut canvas = Canvas::new(&mut bgra, w as i32, h as i32, dpi);
        let _ = render_scene(
            &mut canvas,
            &st.snap,
            &st.cat_previews,
            &st.bed_thumbs,
            tab_index.min(3),
            sy,
            None,
            None,
            st.acc_unlock_hint.as_deref(),
            st.bed_unlock_hint.as_deref(),
            log_w,
            log_h,
            false,
        );
        let mut rgba = vec![0u8; bgra.len()];
        for (d, s) in rgba.chunks_exact_mut(4).zip(bgra.chunks_exact(4)) {
            d[0] = s[2];
            d[1] = s[1];
            d[2] = s[0];
            d[3] = 255;
        }
        (w, h, rgba)
    }

    #[cfg(test)]
    fn simulate_click(&mut self, id: HitId) {
        self.inner.borrow_mut().apply_click(id);
    }

    #[cfg(test)]
    fn simulate_hit_click(&mut self, lx: f32, ly: f32) -> bool {
        let hit = self.inner.borrow().hit_test(lx, ly).map(|h| h.id);
        if let Some(id) = hit {
            self.inner.borrow_mut().apply_click(id);
            true
        } else {
            false
        }
    }
}

impl Drop for SettingsWindow {
    fn drop(&mut self) {
        let (hwnd, big_icon, small_icon) = {
            let mut st = self.inner.borrow_mut();
            let h = st.hwnd;
            st.hwnd = 0;
            // Release all GDI resources cleanly BEFORE DestroyWindow!
            st.backbuffer.take();
            st.fonts.take();
            let bi = st.big_icon;
            let si = st.small_icon;
            st.big_icon = 0;
            st.small_icon = 0;
            (h, bi, si)
        };
        // Strict Win32 teardown order: DestroyWindow BEFORE DestroyIcon!
        if hwnd != 0 {
            SETTINGS_REGISTRY.with(|r| {
                r.borrow_mut().remove(&hwnd);
            });
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
        if big_icon != 0 {
            unsafe {
                let _ = DestroyIcon(big_icon);
            }
        }
        if small_icon != 0 {
            unsafe {
                let _ = DestroyIcon(small_icon);
            }
        }
    }
}

// =============================================================================
// Unit Tests
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_from_config_preserves_defaults() {
        let cfg = CatConfig::default();
        let snap = SettingsSnapshot::from_config(&cfg);
        assert_eq!(snap.skin, CatSkin::Siamese);
        assert_eq!(snap.personality, CatPersonality::Curious);
        assert!(snap.sound_muted);
        assert!(!snap.auto_big_eggs_enabled);
        assert!(!snap.auto_start);
        assert!(snap.autohide_fullscreen);
        assert!(snap.ime_avoid_enabled);
        assert_eq!(snap.discovered_eggs.count(), 0);
        assert_eq!(snap.discovered_eggs.total(), 20);
        assert_eq!(snap.fish_count, cfg.fish_count);
        assert_eq!(snap.primary_name, DEFAULT_PRIMARY_NAME);
        assert_eq!(snap.partner_name, DEFAULT_PARTNER_NAME);
        assert!(snap.ai_monitor_enabled);
        assert!(snap.sunbeam_auto_enabled);
        assert!(!snap.sunbeam_active);
        assert!(!snap.focus_active);
        assert_eq!(snap.focus_remaining_mins, 0);
        assert!((snap.mood_affection - 0.72).abs() < 1e-4);
        assert!((snap.mood_comfort - 0.70).abs() < 1e-4);
        assert_eq!(skin_short_name(CatSkin::SmokyTabby, true), "黑烟狸花");
    }

    #[test]
    fn offscreen_render_all_four_tabs_non_empty_and_distinct() {
        let mut snap = SettingsSnapshot::default();
        snap.discovered_eggs.discover(EggId::WindowMagnet);
        snap.discovered_eggs.discover(EggId::LaserHunt);
        snap.discovered_eggs.discover(EggId::GlassBoop);
        let mut win = SettingsWindow::new(snap);

        // Upload tiny valid cat preview & bed thumbnail plus invalid ones (must never panic).
        let cat_rgba = vec![200u8; 8 * 8 * 4];
        win.update_cat_preview(0, 8, 8, &cat_rgba);
        win.update_cat_preview(1, 0, 0, &[]);
        win.update_cat_preview(5, 8, 8, &cat_rgba);
        win.update_bed_thumbnail(0, 8, 8, &cat_rgba);
        win.update_bed_thumbnail(3, 8, 8, &cat_rgba[..16]);
        win.update_bed_thumbnail(9, 8, 8, &cat_rgba);

        let mut frames = Vec::new();
        for tab in 0..4 {
            let (w, h, rgba) = win.render_to_rgba(tab);
            assert_eq!(w, WINDOW_LOGICAL_W as u32);
            assert_eq!(h, WINDOW_LOGICAL_H as u32);
            assert_eq!(rgba.len(), (w * h * 4) as usize);
            assert!(rgba.chunks_exact(4).all(|p| p[3] == 255));
            frames.push(rgba);

            // Scrolled render must also succeed cleanly without panicking.
            let (_, _, max_h) = win.layout_metrics(tab);
            let (_, _, scrolled) = win.render_to_rgba_scrolled(tab, max_h * 2.0);
            assert_eq!(scrolled.len(), (w * h * 4) as usize);
        }

        for i in 0..4 {
            for j in (i + 1)..4 {
                assert_ne!(frames[i], frames[j], "tab {} and {} should differ", i, j);
            }
        }
    }

    #[test]
    fn hit_test_navigation_and_scroll_clamping() {
        let mut win = SettingsWindow::new(SettingsSnapshot::default());
        assert_eq!(win.active_tab(), 0);

        // Click nav button #1 ("性格与手感")
        assert!(win.simulate_hit_click(100.0, 92.0 + 44.0 + 18.0));
        assert_eq!(win.active_tab(), 1);
        assert_eq!(win.scroll_y(), 0.0);

        // Scroll clamping lower/upper bounds
        win.set_scroll_y(-500.0);
        assert_eq!(win.scroll_y(), 0.0);
        win.set_scroll_y(99_999.0);
        let (_, log_h, content_h) = win.layout_metrics(1);
        let expected_max = (content_h - (log_h - HEADER_H)).max(0.0);
        assert!((win.scroll_y() - expected_max).abs() < 0.5);

        // Switching tab resets scroll to 0
        win.simulate_click(HitId::NavTab(3));
        assert_eq!(win.active_tab(), 3);
        assert_eq!(win.scroll_y(), 0.0);
    }

    #[test]
    fn commands_and_locked_accessory_guard() {
        let mut snap = SettingsSnapshot::default();
        snap.fish_count = 3; // enough for treat (2), NOT enough for Crown (15) or CatTree (20)
        let mut win = SettingsWindow::new(snap);

        // Locked expensive accessory -> no command emitted, unlock hint set
        win.simulate_click(HitId::SelectAccessory(CatAccessory::Crown));
        assert!(win.drain_commands().is_empty());
        assert!(win.inner.borrow().acc_unlock_hint.is_some());

        // Locked expensive bed skin -> no command emitted, unlock hint set
        win.simulate_click(HitId::SelectBedSkin(CatBedSkin::CatTree));
        assert!(win.drain_commands().is_empty());
        assert!(win.inner.borrow().bed_unlock_hint.is_some());

        // Free accessory -> emits SelectAccessory
        win.simulate_click(HitId::SelectAccessory(CatAccessory::BellCollar));
        let cmds = win.drain_commands();
        assert_eq!(
            cmds,
            vec![SettingsCommand::SelectAccessory {
                slot: 0,
                accessory: CatAccessory::BellCollar
            }]
        );

        // Treat button enabled with 3 fish -> emits ToggleTreatStick
        win.simulate_click(HitId::BtnTreat);
        assert_eq!(win.drain_commands(), vec![SettingsCommand::ToggleTreatStick]);

        // Tab 2 toggles emit exact commands
        win.simulate_click(HitId::NavTab(2));
        win.simulate_click(HitId::ToggleImeAvoid);
        win.simulate_click(HitId::WeatherSeg(WeatherMode::Rain));
        win.simulate_click(HitId::NightGlowSeg(NightGlowMode::On));
        win.simulate_click(HitId::ToggleAutoBigEggs);
        win.simulate_click(HitId::ToggleAutoStart);
        assert_eq!(
            win.drain_commands(),
            vec![
                SettingsCommand::SetImeAvoidEnabled(false),
                SettingsCommand::SetWeatherMode(WeatherMode::Rain),
                SettingsCommand::SetNightGlowMode(NightGlowMode::On),
                SettingsCommand::SetAutoBigEggsEnabled(true),
                SettingsCommand::SetAutoStart(true),
            ]
        );
    }

    #[test]
    fn slider_drag_and_scale_presets_clamp() {
        let mut win = SettingsWindow::new(SettingsSnapshot::default());
        win.set_scroll_y(99_999.0);
        let sr = win.inner.borrow().last_slider_rect.expect("slider rect");
        win.inner.borrow_mut().update_slider_from_x(sr.x - 100.0, true);
        let c1 = win.drain_commands();
        assert_eq!(
            c1,
            vec![SettingsCommand::SetScale {
                scale: MIN_SCALE,
                commit: true
            }]
        );
        win.inner.borrow_mut().update_slider_from_x(sr.right() + 100.0, true);
        let c2 = win.drain_commands();
        assert_eq!(
            c2,
            vec![SettingsCommand::SetScale {
                scale: MAX_SCALE,
                commit: true
            }]
        );
        win.simulate_click(HitId::ScalePreset(2));
        assert_eq!(
            win.drain_commands(),
            vec![SettingsCommand::SetScale {
                scale: 1.00,
                commit: true
            }]
        );
    }

    #[test]
    fn high_dpi_work_area_clamping_keeps_bottom_controls_scrollable() {
        // 1920x1080 laptop with 48px taskbar (work = 1920x1032) at 200% DPI:
        // raw desired 1720x1280 must clamp cleanly inside 1896x1008!
        let (w200, h200) = clamp_window_size_to_work_area(2.0, 1920, 1032);
        assert_eq!(w200, 1720);
        assert_eq!(h200, 1008);

        // 1366x728 work area at 150% DPI: raw desired 1290x960 clamps to 1290x704!
        let (w150, h150) = clamp_window_size_to_work_area(1.5, 1366, 728);
        assert_eq!(w150, 1290);
        assert_eq!(h150, 704);

        // Tiny work area respects hard floor 480x380
        let (w_tiny, h_tiny) = clamp_window_size_to_work_area(1.5, 420, 320);
        assert_eq!(w_tiny, 480);
        assert_eq!(h_tiny, 380);

        // Simulated 200% DPI clamped viewport must increase max_scroll so bottom controls remain reachable.
        let mut win = SettingsWindow::new(SettingsSnapshot::default());
        {
            let mut st = win.inner.borrow_mut();
            st.dpi_scale = 2.0;
            st.client_w = w200 as u32;
            st.client_h = h200 as u32;
            st.refresh_layout_cache();
        }
        let (_, log_h, content_h) = win.layout_metrics(0);
        assert!((log_h - (h200 as f32 / 2.0)).abs() < 0.01);
        let expected_max = (content_h - (log_h - HEADER_H)).max(0.0);
        win.set_scroll_y(99_999.0);
        assert!((win.scroll_y() - expected_max).abs() < 0.5);
        assert!(expected_max > 100.0);
    }

    #[test]
    fn slider_capture_loss_commits_scale_and_clears_drag_state() {
        let mut win = SettingsWindow::new(SettingsSnapshot::default());
        win.set_scroll_y(99_999.0);
        let sr = win.inner.borrow().last_slider_rect.expect("slider rect");
        {
            let mut st = win.inner.borrow_mut();
            st.dragging_slider = true;
            st.pressed = Some(HitId::ScaleSlider);
            st.update_slider_from_x(sr.x + sr.w * 0.5, false);
        }
        let preview_cmds = win.drain_commands();
        assert_eq!(preview_cmds.len(), 1);
        let preview_scale = match &preview_cmds[0] {
            SettingsCommand::SetScale { scale, commit } => {
                assert!(!commit);
                *scale
            }
            other => panic!("expected SetScale preview, got {other:?}"),
        };

        // Simulating WM_CAPTURECHANGED mid-drag must commit the scale and clear dragging_slider.
        win.inner.borrow_mut().handle_capture_lost();
        assert!(!win.inner.borrow().dragging_slider);
        assert!(win.inner.borrow().pressed.is_none());
        assert_eq!(
            win.drain_commands(),
            vec![SettingsCommand::SetScale {
                scale: preview_scale,
                commit: true
            }]
        );

        // Subsequent capture loss when not dragging slider emits nothing.
        win.inner.borrow_mut().handle_capture_lost();
        assert!(win.drain_commands().is_empty());
    }

    #[test]
    fn auto_start_registry_path_matching_rejects_old_v1_exe() {
        let current = std::path::Path::new(r"D:\apps\cat-cursor\v2-rust\target\release\cat-app.exe");
        assert!(registry_value_matches_exe(
            r#""D:\apps\cat-cursor\v2-rust\target\release\cat-app.exe""#,
            current
        ));
        assert!(registry_value_matches_exe(
            r"d:/apps/cat-cursor/v2-rust/target/release/CAT-APP.EXE",
            current
        ));
        assert!(registry_value_matches_exe(
            r#""D:\apps\cat-cursor\v2-rust\target\release\cat-app.exe" --silent"#,
            current
        ));
        assert!(!registry_value_matches_exe(
            r#""D:\apps\cat-cursor\CatCursor.exe""#,
            current
        ));
        assert!(!registry_value_matches_exe("", current));
    }

    #[test]
    fn tab3_update_and_custom_skin_buttons_and_english_eggs() {
        let mut snap = SettingsSnapshot::default();
        snap.is_chinese = false;
        snap.in_self_play = true;
        snap.discovered_eggs.discover(EggId::GlassBoop);
        let mut win = SettingsWindow::new(snap);
        win.simulate_click(HitId::NavTab(3));
        win.simulate_click(HitId::BtnCheckUpdate);
        win.simulate_click(HitId::BtnOpenCustomSkinFolder);
        win.simulate_click(HitId::BtnOpenLogFile);
        assert_eq!(
            win.drain_commands(),
            vec![
                SettingsCommand::CheckUpdate,
                SettingsCommand::OpenCustomSkinFolder,
                SettingsCommand::OpenLogFile,
            ]
        );
        // English offscreen render must succeed without panic across all tabs.
        let (w, h, rgba) = win.render_to_rgba(3);
        assert_eq!(rgba.len(), (w * h * 4) as usize);
    }

    #[test]
    fn deskmew_v2_accessories_and_custom_names_and_hit_tests() {
        use cat_core::persistence::PRESET_CAT_NAMES;

        // Every quick-pick preset must belong to cat-core's PRESET_CAT_NAMES.
        for name in QUICK_CAT_NAMES {
            assert!(PRESET_CAT_NAMES.contains(&name), "missing preset {name}");
        }

        // All 11 accessories (including Glasses=8, Beret=12, Hairclip=10) are rendered & guarded.
        let mut snap = SettingsSnapshot::default();
        snap.dual_cat_enabled = true;
        snap.fish_count = 7; // below Glasses(8), Hairclip(10), Beret(12)
        let mut win = SettingsWindow::new(snap);
        assert_eq!(CatAccessory::all().len(), 11);

        // Quick preset capsule hit-test click emits SetCatName for slot 0.
        win.set_scroll_y(200.0);
        let preset_rect = win
            .inner
            .borrow()
            .last_hits
            .iter()
            .find(|h| h.id == HitId::SelectPresetName(2))
            .map(|h| h.rect)
            .expect("preset capsule hit rect");
        assert!(win.simulate_hit_click(
            preset_rect.x + preset_rect.w * 0.5,
            preset_rect.y + preset_rect.h * 0.5
        ));
        assert_eq!(
            win.drain_commands(),
            vec![SettingsCommand::SetCatName {
                slot: 0,
                name: QUICK_CAT_NAMES[2].to_string(),
            }]
        );
        assert_eq!(win.inner.borrow().snap.primary_name, QUICK_CAT_NAMES[2]);

        // Sanitization & partner slot rename.
        win.inner.borrow_mut().apply_cat_name(1, "  \n  ".to_string());
        assert_eq!(
            win.drain_commands(),
            vec![SettingsCommand::SetCatName {
                slot: 1,
                name: DEFAULT_PARTNER_NAME.to_string(),
            }]
        );

        // Locked new 2.0 accessories fail gracefully when fish < price.
        for acc in [CatAccessory::Glasses, CatAccessory::Beret, CatAccessory::Hairclip] {
            win.simulate_click(HitId::SelectAccessory(acc));
            assert!(win.drain_commands().is_empty());
        }

        // Once fish >= 12, all 3 new accessories emit SelectAccessory cleanly.
        win.inner.borrow_mut().snap.fish_count = 20;
        for acc in [CatAccessory::Glasses, CatAccessory::Beret, CatAccessory::Hairclip] {
            win.simulate_click(HitId::SelectAccessory(acc));
            assert_eq!(
                win.drain_commands(),
                vec![SettingsCommand::SelectAccessory {
                    slot: 0,
                    accessory: acc,
                }]
            );
        }

        // Offscreen render of Tab 0 with 11 accessories & dual-cat name editor succeeds.
        let (_, _, content_h0) = win.layout_metrics(0);
        assert!(content_h0 > 950.0, "Tab 0 content height should include 3-row accessories");
        let (w, h, rgba) = win.render_to_rgba(0);
        assert_eq!(rgba.len(), (w * h * 4) as usize);
    }

    #[test]
    fn deskmew_v2_tab2_companion_controls_and_tab3_20_eggs_scroll() {
        let mut snap = SettingsSnapshot::default();
        for egg in EggId::ALL {
            snap.discovered_eggs.discover(egg);
        }
        assert_eq!(snap.discovered_eggs.count(), 20);
        let mut win = SettingsWindow::new(snap);

        // Switch to Tab 2 and click 2.0 companion controls via real hit-test coordinates.
        win.simulate_click(HitId::NavTab(2));
        let click_by_id = |w: &mut SettingsWindow, id: HitId| {
            let rect = w
                .inner
                .borrow()
                .last_hits
                .iter()
                .find(|h| h.id == id)
                .map(|h| h.rect)
                .unwrap_or_else(|| panic!("expected hit rect for {id:?}"));
            assert!(w.simulate_hit_click(rect.x + rect.w * 0.5, rect.y + rect.h * 0.5));
        };

        click_by_id(&mut win, HitId::BtnFocus25);
        click_by_id(&mut win, HitId::BtnStopFocus);
        click_by_id(&mut win, HitId::BtnFocus45);
        click_by_id(&mut win, HitId::ToggleSunbeamAuto);
        click_by_id(&mut win, HitId::BtnToggleSunbeamNow);
        click_by_id(&mut win, HitId::ToggleAiMonitor);
        click_by_id(&mut win, HitId::BtnPreviewAi(1));
        click_by_id(&mut win, HitId::BtnPreviewAi(2));
        click_by_id(&mut win, HitId::BtnPreviewAi(3));
        click_by_id(&mut win, HitId::BtnPreviewAi(4));

        assert_eq!(
            win.drain_commands(),
            vec![
                SettingsCommand::StartFocus(25),
                SettingsCommand::StopFocus,
                SettingsCommand::StartFocus(45),
                SettingsCommand::ToggleSunbeamAuto(false),
                SettingsCommand::ToggleSunbeamNow,
                SettingsCommand::ToggleAiMonitor(false),
                SettingsCommand::PreviewAiStatus(1),
                SettingsCommand::PreviewAiStatus(2),
                SettingsCommand::PreviewAiStatus(3),
                SettingsCommand::PreviewAiStatus(4),
            ]
        );

        // Tab 3 with 20 eggs (2x10 grid) scrolls cleanly all the way down to About buttons.
        win.simulate_click(HitId::NavTab(3));
        let (_, log_h, content_h3) = win.layout_metrics(3);
        let expected_max = (content_h3 - (log_h - HEADER_H)).max(0.0);
        assert!(content_h3 > 1100.0, "Tab 3 should fit 2x10 eggs + guide + about");
        win.set_scroll_y(99_999.0);
        assert!((win.scroll_y() - expected_max).abs() < 0.5);

        // Bottom About buttons must all be visible & hit-testable at max_scroll.
        for btn in [
            HitId::BtnCheckUpdate,
            HitId::BtnOpenCustomSkinFolder,
            HitId::BtnOpenLogFile,
        ] {
            assert!(
                win.inner.borrow().last_hits.iter().any(|h| h.id == btn),
                "bottom button {btn:?} must be reachable at max_scroll"
            );
        }

        let (w, h, rgba_top) = win.render_to_rgba(3);
        let (_, _, rgba_bot) = win.render_to_rgba_scrolled(3, expected_max);
        assert_eq!(rgba_top.len(), (w * h * 4) as usize);
        assert_ne!(rgba_top, rgba_bot);
    }
}
