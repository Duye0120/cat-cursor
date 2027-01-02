//! Multi-window `windows-rs` DirectComposition transparent topmost click-through overlays,
//! dynamic tray menu, passive `WM_INPUT` raw keyboard observation, and procedural cat sound engine.

pub mod cat_bed_window;
pub mod companion_overlays;
pub mod icon;
pub mod settings;
pub mod sound;
pub mod toy_overlays;

use core::ffi::c_void;
use core::mem::size_of;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Instant;

use glam::Vec2;
use windows::core::{w, Interface, IUnknown, PCWSTR};
use windows::Win32::Foundation::{
    BOOL, COLORREF, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice2, IDCompositionDesktopDevice, IDCompositionDevice2,
    IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
    ScreenToClient, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetCapture, ReleaseCapture, SetCapture, VK_LBUTTON,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CheckMenuItem, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon,
    DestroyMenu, DestroyWindow, DispatchMessageW, EnumWindows, GetCursorPos, GetSystemMetrics,
    GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    LoadCursorW, PeekMessageW, PostMessageW, PostQuitMessage, RegisterClassW,
    RegisterWindowMessageW, SendMessageW, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, TrackPopupMenu, TranslateMessage, UpdateLayeredWindow, GWL_EXSTYLE, HICON, HMENU,
    HTCLIENT, HTTRANSPARENT, ICON_BIG, ICON_SMALL, IDC_ARROW, MF_CHECKED, MF_GRAYED, MF_POPUP,
    MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, PM_REMOVE, SM_CXICON, SM_CXSMICON, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE,
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, ULW_ALPHA,
    WM_APP, WM_CAPTURECHANGED, WM_DESTROY, WM_DPICHANGED, WM_INPUT, WM_LBUTTONDBLCLK,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEWHEEL, WM_NCHITTEST, WM_NULL, WM_QUIT, WM_RBUTTONUP,
    WM_SETICON, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use cat_core::persistence::{sanitize_cat_name, DEFAULT_PARTNER_NAME, DEFAULT_PRIMARY_NAME};
use cat_core::{
    accessory_price, CatAccessory, CatAction, CatBedLayout, CatBedSkin, CatPersonality, CatSkin,
};
use cat_sense::{KeyboardEvent, RawKeyboardMonitor};

pub use cat_bed_window::{CatBedEvent, CatBedMenuState, CatBedWindow, WorkAreaRect};
pub use companion_overlays::{
    CompanionOverlaySuite, DeskGiftOverlay, DeskGiftRenderParams, SunbeamOverlay,
    SunbeamRenderParams, ToastBubbleOverlay, DESK_GIFT_CANVAS_H, DESK_GIFT_CANVAS_W,
    DESK_GIFT_SPARKLE_DURATION, SUNBEAM_DEFAULT_H, SUNBEAM_DEFAULT_W, SUNBEAM_MAX_ALPHA,
};
pub use icon::{create_hicon_from_rgba, destroy_hicon, tight_alpha_square_crop};
pub use settings::{
    is_auto_start_enabled, set_auto_start_enabled, SettingsCommand, SettingsSnapshot,
    SettingsWindow,
};
pub use sound::{CatSoundEngine, CatSoundKind};
pub use toy_overlays::{
    render_clip_fish_overlay, render_fish_tug_overlay, render_laser_overlay,
    render_screen_glass_overlay, render_treat_overlay, render_weather_overlay,
    render_yarn_overlay, treat_tip_position_screen, treat_window_origin_for_tip,
    weather_has_visible_particles, ClipFishRenderParams, DirtyRect, FireflySample,
    FishCrumbSample, FishTugRenderParams, FishTugVisual, GlassPawPrint, LaserRenderParams,
    LaserTrailSample, RainDropSample, RainSplashSample, ScreenGlassRenderParams, SnowFlakeSample,
    SnowPawPrintSample, ToyOverlaySuite, TreatRenderParams, WeatherFrameParams,
    WeatherVisualMode, YarnRenderParams, CLIP_FISH_CANVAS_H, CLIP_FISH_CANVAS_W,
    CLIP_TOTAL_DURATION, FISH_MAX_CRUMBS, FISH_TUG_DEFAULT_H, FISH_TUG_DEFAULT_W, GLASS_CANVAS_H,
    GLASS_CANVAS_W, LASER_CANVAS_H, LASER_CANVAS_W, LASER_MAX_TRAIL, TREAT_CANVAS_H,
    TREAT_CANVAS_W, YARN_CANVAS_H, YARN_CANVAS_W, YARN_TAIL_NODES,
};

const WM_TRAY_ICON: u32 = WM_APP + 101;
const TRAY_UID: u32 = 2026;
const CLICK_MAX_DIST_PX: i32 = 5;
const CLICK_MAX_MS: u128 = 240;

// Menu command IDs
const CMD_TOGGLE_DUAL: usize = 1000;
const CMD_TOGGLE_SOUND: usize = 1001;
const CMD_TOGGLE_CLICK_THROUGH: usize = 1002;
const CMD_TOGGLE_WINDOW_PERCH: usize = 1003;
const CMD_TOGGLE_AUTOHIDE_FS: usize = 1004;
const CMD_BED_TOGGLE: usize = 3000;
const CMD_BED_WAKE_ALL: usize = 3001;
const CMD_BED_SKIN_BASE: usize = 3010;
const CMD_BED_LAYOUT_BASE: usize = 3020;
const CMD_OPEN_SETTINGS: usize = 6000;
const CMD_TOGGLE_PAUSE: usize = 6001;
const CMD_OPEN_LOG: usize = 6002;
const CMD_CHECK_UPDATE: usize = 6003;
const CMD_OPEN_ABOUT: usize = 6004;
const CMD_TOY_TREAT: usize = 6100;
const CMD_TOY_LASER: usize = 6101;
const CMD_TOY_YARN: usize = 6102;
const CMD_TOY_FISH_TUG: usize = 6103;
const CMD_TOY_SCREEN_GLASS: usize = 6104;
const CMD_TOY_SPIDER: usize = 6105;
const CMD_FOCUS_25: usize = 6200;
const CMD_FOCUS_45: usize = 6201;
const CMD_FOCUS_STATUS: usize = 6202;
const CMD_FOCUS_STOP: usize = 6203;
const CMD_TOGGLE_SUNBEAM: usize = 6210;
const CMD_TOGGLE_AI_MONITOR: usize = 6220;
const CMD_AI_PREVIEW_THINKING: usize = 6221;
const CMD_AI_PREVIEW_CODING: usize = 6222;
const CMD_AI_PREVIEW_DONE: usize = 6223;
const CMD_AI_PREVIEW_APPROVAL: usize = 6224;
const CMD_EXIT: usize = 9001;

// Slot submenus: base + slot * 100
// Skin: +0..=1, Personality: +10..=14, Accessory: +20..=30
const CMD_SLOT_BASE: usize = 2000;
const CMD_SLOT_STRIDE: usize = 100;

const CMD_PREVIEW_KNEAD: usize = 4001;
const CMD_PREVIEW_GROOM: usize = 4002;
const CMD_PREVIEW_STRETCH: usize = 4003;
const CMD_PREVIEW_CHIN: usize = 4004;
const CMD_PREVIEW_SWAT: usize = 4005;
const CMD_PREVIEW_ROLL: usize = 4006;
const CMD_PREVIEW_DIZZY: usize = 4007;
const CMD_PREVIEW_FISH: usize = 4008;

const CMD_SCALE_MINI: usize = 5000;
const CMD_SCALE_SMALL: usize = 5001;
const CMD_SCALE_STD: usize = 5002;
const CMD_SCALE_LARGE: usize = 5003;

/// Per-cat configuration mirrored in the system tray menu checkmarks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatMenuSlot {
    pub skin: CatSkin,
    pub personality: CatPersonality,
    pub accessory: CatAccessory,
}

impl Default for CatMenuSlot {
    fn default() -> Self {
        Self {
            skin: CatSkin::Siamese,
            personality: CatPersonality::default_primary(),
            accessory: CatAccessory::None,
        }
    }
}

/// Complete tray menu checkmark snapshot shared by both cat windows.
#[derive(Debug, Clone, PartialEq)]
pub struct TrayMenuState {
    pub is_chinese: bool,
    pub dual_cat_enabled: bool,
    pub sound_enabled: bool,
    pub full_click_through: bool,
    pub window_perch_enabled: bool,
    pub autohide_fullscreen: bool,
    pub cat_bed_enabled: bool,
    pub cat_bed_skin: CatBedSkin,
    pub cat_bed_layout: CatBedLayout,
    pub paused: bool,
    pub fish_count: u32,
    pub unlocked_accessories: [bool; 11],
    pub treat_active: bool,
    pub laser_active: bool,
    pub yarn_active: bool,
    pub fish_tug_active: bool,
    pub screen_glass_active: bool,
    pub spider_active: bool,
    pub user_scale: f32,
    pub slots: [CatMenuSlot; 2],
    pub primary_name: String,
    pub partner_name: String,
    pub focus_active: bool,
    pub focus_remaining_mins: u32,
    pub sunbeam_active: bool,
    pub ai_monitor_enabled: bool,
}

impl Default for TrayMenuState {
    fn default() -> Self {
        Self {
            is_chinese: true,
            dual_cat_enabled: false,
            sound_enabled: false,
            full_click_through: false,
            window_perch_enabled: true,
            autohide_fullscreen: true,
            cat_bed_enabled: true,
            cat_bed_skin: CatBedSkin::CloudCushion,
            cat_bed_layout: CatBedLayout::Auto,
            paused: false,
            fish_count: 10,
            unlocked_accessories: [
                true, true, true, true, true, false, false, false, false, false, false,
            ],
            treat_active: false,
            laser_active: false,
            yarn_active: false,
            fish_tug_active: false,
            screen_glass_active: false,
            spider_active: false,
            user_scale: 0.78,
            slots: [
                CatMenuSlot {
                    skin: CatSkin::Siamese,
                    personality: CatPersonality::default_primary(),
                    accessory: CatAccessory::None,
                },
                CatMenuSlot {
                    skin: CatSkin::SmokyTabby,
                    personality: CatPersonality::default_partner(),
                    accessory: CatAccessory::None,
                },
            ],
            primary_name: DEFAULT_PRIMARY_NAME.to_string(),
            partner_name: DEFAULT_PARTNER_NAME.to_string(),
            focus_active: false,
            focus_remaining_mins: 0,
            sunbeam_active: false,
            ai_monitor_enabled: true,
        }
    }
}

/// User & system events emitted from a cat overlay window or the shared system tray menu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlatformEvent {
    Click,
    Wheel(i16),
    /// Passive global mouse wheel scroll observed via RawInput (`RIDEV_INPUTSINK`, never swallowed).
    GlobalWheel(i16),
    RawKey(KeyboardEvent),
    ToggleDualCat,
    ToggleSound,
    ToggleClickThrough,
    ToggleWindowPerch,
    ToggleAutohideFullscreen,
    ToggleCatBed,
    WakeAllCatsFromBed,
    SetCatBedSkin(CatBedSkin),
    SetCatBedLayout(CatBedLayout),
    OpenSettings,
    OpenAbout,
    CheckUpdate,
    OpenLogFile,
    TogglePause,
    ToggleTreatStick,
    ToggleLaserPointer,
    ToggleYarnBall,
    ToggleFishTug,
    ToggleScreenGlass,
    TriggerSpiderRighting,
    StartFocus(u32),
    StopFocus,
    ToggleSunbeam,
    ToggleAiMonitor,
    PreviewAiStatus(u8),
    SetSlotSkin { slot: usize, skin: CatSkin },
    SetSlotPersonality { slot: usize, personality: CatPersonality },
    SetSlotAccessory { slot: usize, accessory: CatAccessory },
    PreviewAction(CatAction),
    PreviewMouthFish,
    SetScale(f32),
    DpiChanged(f32),
    Exit,
}

struct WindowEntry {
    click_through: bool,
    mouse_down: bool,
    mouse_down_pos: POINT,
    mouse_down_at: Option<Instant>,
    drag_promoted: bool,
    dpi_scale: f32,
    pending_events: Vec<PlatformEvent>,
    raw_keyboard: Option<RawKeyboardMonitor>,
    raw_mouse_registered: bool,
    has_tray: bool,
}

impl Default for WindowEntry {
    fn default() -> Self {
        Self {
            click_through: true,
            mouse_down: false,
            mouse_down_pos: POINT::default(),
            mouse_down_at: None,
            drag_promoted: false,
            dpi_scale: 1.0,
            pending_events: Vec::new(),
            raw_keyboard: None,
            raw_mouse_registered: false,
            has_tray: false,
        }
    }
}

struct ThreadPlatformState {
    windows: HashMap<isize, WindowEntry>,
    primary_hwnd: isize,
    tray_alive: bool,
    menu_state: TrayMenuState,
    quit_requested: bool,
    last_tray_open_at: Option<Instant>,
}

thread_local! {
    static STATE: RefCell<ThreadPlatformState> = RefCell::new(ThreadPlatformState {
        windows: HashMap::new(),
        primary_hwnd: 0,
        tray_alive: false,
        menu_state: TrayMenuState::default(),
        quit_requested: false,
        last_tray_open_at: None,
    });
}

/// Drain all pending Win32 messages for every overlay window on the current thread.
/// Returns `false` if `WM_QUIT` was received.
pub fn pump_thread_messages() -> bool {
    let mut alive = true;
    unsafe {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            if msg.message == WM_QUIT {
                alive = false;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    let quit = STATE.with(|s| {
        let st = s.borrow();
        st.quit_requested
    });
    alive && !quit
}

/// Registered Win32 window message broadcast by a second launch to wake the running instance.
pub fn single_instance_activate_msg() -> u32 {
    static MSG_ID: OnceLock<u32> = OnceLock::new();
    *MSG_ID.get_or_init(|| unsafe { RegisterWindowMessageW(w!("CatCursorV2_ActivateSettings")) })
}

/// Topmost borderless DirectComposition overlay window hosting one zero-copy `CatSurface`
/// (with on-demand Win32 `WS_EX_LAYERED` + `UpdateLayeredWindow` software fallback presentation).
pub struct OverlayWindow {
    hwnd: HWND,
    // Option wrappers guarantee DComp COM handles are released BEFORE DestroyWindow in Drop.
    dcomp_desktop: Option<IDCompositionDesktopDevice>,
    dcomp_device: Option<IDCompositionDevice2>,
    dcomp_target: Option<IDCompositionTarget>,
    dcomp_visual: Option<IDCompositionVisual>,
    tray_icon: Option<HICON>,
    big_icon: Option<HICON>,
    small_icon: Option<HICON>,
    has_tray: bool,
    width: u32,
    height: u32,
    pos_x: i32,
    pos_y: i32,
    dpi_scale: f32,
    last_click_through: bool,
    visible: bool,
    // Lazy software-fallback presentation state (never allocated on the normal GPU path).
    software_mode: bool,
    sw_screen_dc: HDC,
    sw_mem_dc: HDC,
    sw_dib: HBITMAP,
    sw_old_obj: HGDIOBJ,
    sw_dib_bits: *mut u8,
    sw_dib_size: (u32, u32),
}

impl OverlayWindow {
    #[allow(clippy::too_many_arguments)]
    pub fn create(
        width: u32,
        height: u32,
        initial_x: i32,
        initial_y: i32,
        initial_skin: CatSkin,
        initial_user_scale: f32,
        has_tray: bool,
        register_raw_keyboard: bool,
    ) -> windows::core::Result<Self> {
        let class_name = w!("CatCursorV2Overlay");
        let hinstance = unsafe { GetModuleHandleW(None)? };
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
            lpszClassName: class_name,
            ..Default::default()
        };
        unsafe {
            let _ = RegisterClassW(&wc);
        }

        let ex_style = WS_EX_NOREDIRECTIONBITMAP
            | WS_EX_TOPMOST
            | WS_EX_TOOLWINDOW
            | WS_EX_NOACTIVATE
            | WS_EX_TRANSPARENT;

        let hwnd = unsafe {
            CreateWindowExW(
                ex_style,
                class_name,
                w!("DeskMew 2.0"),
                WS_POPUP,
                initial_x,
                initial_y,
                width as i32,
                height as i32,
                None,
                None,
                hinstance,
                None,
            )?
        };

        let dcomp_init = (|| -> windows::core::Result<(
            IDCompositionDesktopDevice,
            IDCompositionDevice2,
            IDCompositionTarget,
            IDCompositionVisual,
        )> {
            let desktop: IDCompositionDesktopDevice =
                unsafe { DCompositionCreateDevice2(Option::<&IUnknown>::None)? };
            let device: IDCompositionDevice2 = desktop.cast()?;
            let target: IDCompositionTarget = unsafe { desktop.CreateTargetForHwnd(hwnd, true)? };
            let visual2 = unsafe { device.CreateVisual()? };
            let visual: IDCompositionVisual = visual2.cast()?;
            unsafe {
                target.SetRoot(&visual)?;
                device.Commit()?;
            }
            Ok((desktop, device, target, visual))
        })();

        let (dcomp_desktop, dcomp_device, dcomp_target, dcomp_visual) = match dcomp_init {
            Ok(tuple) => tuple,
            Err(err) => {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                return Err(err);
            }
        };

        let dpi = unsafe { GetDpiForWindow(hwnd) };
        let dpi_scale = if dpi == 0 {
            1.0
        } else {
            (dpi as f32 / 96.0).max(0.75)
        };

        let (raw_keyboard, raw_mouse_registered) = if register_raw_keyboard {
            let mut mon = RawKeyboardMonitor::new();
            let _ = mon.register(hwnd.0 as isize);
            let mouse_ok = cat_sense::input::register_raw_mouse(hwnd.0 as isize);
            (Some(mon), mouse_ok)
        } else {
            (None, false)
        };

        let key = hwnd.0 as isize;
        STATE.with(|s| {
            let mut st = s.borrow_mut();
            st.windows.insert(
                key,
                WindowEntry {
                    dpi_scale,
                    raw_keyboard,
                    raw_mouse_registered,
                    has_tray,
                    ..WindowEntry::default()
                },
            );
            if has_tray || st.primary_hwnd == 0 {
                st.primary_hwnd = key;
                st.menu_state.user_scale = initial_user_scale;
                st.menu_state.slots[0].skin = initial_skin;
            }
        });

        unsafe {
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST_VAL,
                initial_x,
                initial_y,
                width as i32,
                height as i32,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }

        let tray_icon = if has_tray {
            let ic = icon::create_cat_tray_icon(initial_skin);
            let tip = STATE.with(|s| format_tray_tip(&s.borrow().menu_state));
            let added = add_tray_icon(hwnd, ic.unwrap_or_default(), &tip);
            STATE.with(|s| s.borrow_mut().tray_alive = added);
            ic
        } else {
            None
        };

        Ok(Self {
            hwnd,
            dcomp_desktop: Some(dcomp_desktop),
            dcomp_device: Some(dcomp_device),
            dcomp_target: Some(dcomp_target),
            dcomp_visual: Some(dcomp_visual),
            tray_icon,
            big_icon: None,
            small_icon: None,
            has_tray,
            width,
            height,
            pos_x: initial_x,
            pos_y: initial_y,
            dpi_scale,
            last_click_through: true,
            visible: true,
            software_mode: false,
            sw_screen_dc: HDC::default(),
            sw_mem_dc: HDC::default(),
            sw_dib: HBITMAP::default(),
            sw_old_obj: HGDIOBJ::default(),
            sw_dib_bits: core::ptr::null_mut(),
            sw_dib_size: (0, 0),
        })
    }

    fn release_software_surface(&mut self) {
        unsafe {
            if !self.sw_mem_dc.0.is_null() {
                if !self.sw_old_obj.0.is_null() {
                    let _ = SelectObject(self.sw_mem_dc, self.sw_old_obj);
                }
                let _ = DeleteDC(self.sw_mem_dc);
            }
            if !self.sw_dib.0.is_null() {
                let _ = DeleteObject(HGDIOBJ(self.sw_dib.0));
            }
            if !self.sw_screen_dc.0.is_null() {
                let _ = ReleaseDC(None, self.sw_screen_dc);
            }
        }
        self.sw_screen_dc = HDC::default();
        self.sw_mem_dc = HDC::default();
        self.sw_dib = HBITMAP::default();
        self.sw_old_obj = HGDIOBJ::default();
        self.sw_dib_bits = core::ptr::null_mut();
        self.sw_dib_size = (0, 0);
    }

    fn ensure_software_window(&mut self) -> windows::core::Result<()> {
        if self.software_mode {
            return Ok(());
        }
        // Release DirectComposition references before replacing the WS_EX_NOREDIRECTIONBITMAP HWND.
        self.dcomp_target.take();
        self.dcomp_visual.take();
        self.dcomp_device.take();
        self.dcomp_desktop.take();

        let class_name = w!("CatCursorV2Overlay");
        let hinstance = unsafe { GetModuleHandleW(None)? };
        let mut ex_style =
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        if self.last_click_through {
            ex_style |= WS_EX_TRANSPARENT;
        }
        let new_hwnd = unsafe {
            CreateWindowExW(
                ex_style,
                class_name,
                w!("DeskMew 2.0"),
                WS_POPUP,
                self.pos_x,
                self.pos_y,
                self.width.max(1) as i32,
                self.height.max(1) as i32,
                None,
                None,
                hinstance,
                None,
            )?
        };

        let old_hwnd = self.hwnd;
        let old_key = old_hwnd.0 as isize;
        let new_key = new_hwnd.0 as isize;
        let had_raw_kb = STATE.with(|s| {
            let mut st = s.borrow_mut();
            let mut entry = st.windows.remove(&old_key).unwrap_or_default();
            let kb = entry.raw_keyboard.is_some();
            if let Some(mon) = entry.raw_keyboard.as_mut() {
                let _ = mon.register(new_key);
                entry.raw_mouse_registered = cat_sense::input::register_raw_mouse(new_key);
            }
            entry.mouse_down = false;
            entry.drag_promoted = false;
            entry.mouse_down_at = None;
            st.windows.insert(new_key, entry);
            if st.primary_hwnd == old_key {
                st.primary_hwnd = new_key;
            }
            kb
        });
        let _ = had_raw_kb;

        if self.has_tray {
            remove_tray_icon(old_hwnd);
            let tip = STATE.with(|s| format_tray_tip(&s.borrow().menu_state));
            let added = add_tray_icon(new_hwnd, self.tray_icon.unwrap_or_default(), &tip);
            STATE.with(|s| s.borrow_mut().tray_alive = added);
        }
        unsafe {
            if let Some(big) = self.big_icon {
                let _ = SendMessageW(new_hwnd, WM_SETICON, WPARAM(ICON_BIG as usize), LPARAM(big.0 as isize));
            }
            if let Some(sm) = self.small_icon {
                let _ = SendMessageW(new_hwnd, WM_SETICON, WPARAM(ICON_SMALL as usize), LPARAM(sm.0 as isize));
            }
            let _ = DestroyWindow(old_hwnd);
            let _ = ShowWindow(
                new_hwnd,
                if self.visible { SW_SHOWNOACTIVATE } else { SW_HIDE },
            );
        }
        self.hwnd = new_hwnd;
        self.software_mode = true;
        Ok(())
    }

    fn ensure_software_dib(&mut self, width: u32, height: u32) -> windows::core::Result<()> {
        let w = width.max(1);
        let h = height.max(1);
        if self.sw_dib_size == (w, h)
            && !self.sw_mem_dc.0.is_null()
            && !self.sw_dib.0.is_null()
            && !self.sw_dib_bits.is_null()
        {
            return Ok(());
        }
        let _ = (w as usize)
            .checked_mul(h as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or_else(windows::core::Error::from_win32)?;
        self.release_software_surface();

        let screen_dc = unsafe { GetDC(None) };
        if screen_dc.0.is_null() {
            return Err(windows::core::Error::from_win32());
        }
        let mem_dc = unsafe { CreateCompatibleDC(screen_dc) };
        if mem_dc.0.is_null() {
            unsafe {
                let _ = ReleaseDC(None, screen_dc);
            }
            return Err(windows::core::Error::from_win32());
        }
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = core::ptr::null_mut();
        let h_dib = match unsafe {
            CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, HANDLE::default(), 0)
        } {
            Ok(bmp) if !bmp.0.is_null() && !bits.is_null() => bmp,
            Ok(bmp) => {
                if !bmp.0.is_null() {
                    unsafe {
                        let _ = DeleteObject(HGDIOBJ(bmp.0));
                    }
                }
                unsafe {
                    let _ = DeleteDC(mem_dc);
                    let _ = ReleaseDC(None, screen_dc);
                }
                return Err(windows::core::Error::from_win32());
            }
            Err(err) => {
                unsafe {
                    let _ = DeleteDC(mem_dc);
                    let _ = ReleaseDC(None, screen_dc);
                }
                return Err(err);
            }
        };
        let old_obj = unsafe { SelectObject(mem_dc, HGDIOBJ(h_dib.0)) };
        self.sw_screen_dc = screen_dc;
        self.sw_mem_dc = mem_dc;
        self.sw_dib = h_dib;
        self.sw_old_obj = old_obj;
        self.sw_dib_bits = bits as *mut u8;
        self.sw_dib_size = (w, h);
        Ok(())
    }

    /// Software fallback presenter: lazily switches this overlay to a Win32 `WS_EX_LAYERED`
    /// window backed by a 32bpp top-down premultiplied BGRA DIB and presents via `UpdateLayeredWindow`.
    /// Never called on the normal GPU DirectComposition path.
    pub fn present_software_bgra(
        &mut self,
        width: u32,
        height: u32,
        bgra: &[u8],
    ) -> windows::core::Result<()> {
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or_else(windows::core::Error::from_win32)?;
        if bgra.len() < expected || width == 0 || height == 0 {
            return Ok(());
        }
        self.ensure_software_window()?;
        self.ensure_software_dib(width, height)?;
        self.width = width;
        self.height = height;
        unsafe {
            core::ptr::copy_nonoverlapping(bgra.as_ptr(), self.sw_dib_bits, expected);
        }
        let dst_pt = POINT {
            x: self.pos_x,
            y: self.pos_y,
        };
        let src_pt = POINT { x: 0, y: 0 };
        let sz = SIZE {
            cx: width as i32,
            cy: height as i32,
        };
        let bf = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            UpdateLayeredWindow(
                self.hwnd,
                self.sw_screen_dc,
                Some(&dst_pt),
                Some(&sz),
                self.sw_mem_dc,
                Some(&src_pt),
                COLORREF(0),
                Some(&bf),
                ULW_ALPHA,
            )
        }
    }

    pub fn hwnd(&self) -> isize {
        self.hwnd.0 as isize
    }

    pub fn visual_ptr(&self) -> *mut c_void {
        self.dcomp_visual
            .as_ref()
            .map(|v| v.as_raw())
            .unwrap_or(core::ptr::null_mut())
    }

    pub fn has_dcomp_visual(&self) -> bool {
        self.dcomp_visual.is_some()
    }

    pub fn is_software_mode(&self) -> bool {
        self.software_mode
    }

    pub fn commit_dcomp(&self) {
        if let Some(dev) = &self.dcomp_device {
            unsafe {
                let _ = dev.Commit();
            }
        }
    }

    pub fn dpi_scale(&self) -> f32 {
        self.dpi_scale
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    pub fn set_visible(&mut self, visible: bool) {
        if visible == self.visible {
            return;
        }
        self.visible = visible;
        if !visible {
            self.set_click_through(true);
            let key = self.hwnd.0 as isize;
            let had_capture = STATE.with(|s| {
                if let Some(entry) = s.borrow_mut().windows.get_mut(&key) {
                    let was_down = entry.mouse_down;
                    entry.mouse_down = false;
                    entry.drag_promoted = false;
                    entry.mouse_down_at = None;
                    was_down
                } else {
                    false
                }
            });
            if had_capture && unsafe { GetCapture() == self.hwnd } {
                unsafe {
                    let _ = ReleaseCapture();
                }
            }
        }
        unsafe {
            let _ = ShowWindow(
                self.hwnd,
                if visible { SW_SHOWNOACTIVATE } else { SW_HIDE },
            );
        }
    }

    pub fn set_position(&mut self, x: i32, y: i32) {
        if x != self.pos_x || y != self.pos_y {
            self.pos_x = x;
            self.pos_y = y;
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST_VAL,
                    x,
                    y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
                );
            }
        }
    }

    pub fn set_size(&mut self, width: u32, height: u32) {
        if width != self.width || height != self.height {
            self.width = width;
            self.height = height;
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST_VAL,
                    self.pos_x,
                    self.pos_y,
                    width as i32,
                    height as i32,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
            }
        }
    }

    /// Cached dynamic click-through toggle: calls `SetWindowLongPtrW` ONLY when state flips!
    pub fn set_click_through(&mut self, transparent: bool) {
        if transparent == self.last_click_through {
            return;
        }
        self.last_click_through = transparent;
        let key = self.hwnd.0 as isize;
        STATE.with(|s| {
            if let Some(entry) = s.borrow_mut().windows.get_mut(&key) {
                entry.click_through = transparent;
            }
        });
        unsafe {
            let cur = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            let next = if transparent {
                cur | (WS_EX_TRANSPARENT.0 as isize)
            } else {
                cur & !(WS_EX_TRANSPARENT.0 as isize)
            };
            let _ = SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, next);
        }
    }

    /// Replace the system tray icon with a newly generated high-DPI 3D `HICON` (takes ownership).
    pub fn set_tray_hicon(&mut self, raw_hicon: isize) {
        if !self.has_tray || raw_hicon == 0 {
            if raw_hicon != 0 {
                icon::destroy_hicon(raw_hicon);
            }
            return;
        }
        let h = HICON(raw_hicon as *mut c_void);
        let tip_opt = STATE.with(|s| {
            let st = s.borrow();
            if st.tray_alive {
                Some(format_tray_tip(&st.menu_state))
            } else {
                None
            }
        });
        if let Some(tip) = tip_opt {
            modify_tray_icon(self.hwnd, h, &tip);
        }
        if let Some(old) = self.tray_icon.replace(h) {
            unsafe {
                let _ = DestroyIcon(old);
            }
        }
    }

    /// Assign both `ICON_BIG` and `ICON_SMALL` via `WM_SETICON` (takes ownership of both handles).
    pub fn set_window_icons(&mut self, big_raw: isize, small_raw: isize) {
        unsafe {
            if big_raw != 0 {
                let h = HICON(big_raw as *mut c_void);
                let _ = SendMessageW(self.hwnd, WM_SETICON, WPARAM(ICON_BIG as usize), LPARAM(big_raw));
                if let Some(old) = self.big_icon.replace(h) {
                    let _ = DestroyIcon(old);
                }
            }
            if small_raw != 0 {
                let h = HICON(small_raw as *mut c_void);
                let _ = SendMessageW(self.hwnd, WM_SETICON, WPARAM(ICON_SMALL as usize), LPARAM(small_raw));
                if let Some(old) = self.small_icon.replace(h) {
                    let _ = DestroyIcon(old);
                }
            }
        }
    }

    /// Query the system big/small icon sizes in physical pixels.
    pub fn system_icon_sizes() -> (u32, u32) {
        unsafe {
            let big = GetSystemMetrics(SM_CXICON).clamp(24, 128) as u32;
            let sm = GetSystemMetrics(SM_CXSMICON).clamp(16, 64) as u32;
            (big, sm)
        }
    }

    /// Update tray icon to match the primary cat skin (no-op on partner window).
    pub fn update_skin_icon(&mut self, skin: CatSkin) {
        if !self.has_tray {
            return;
        }
        let new_icon = icon::create_cat_tray_icon(skin);
        if let Some(h) = new_icon {
            let tip_opt = STATE.with(|s| {
                let st = s.borrow();
                if st.tray_alive {
                    Some(format_tray_tip(&st.menu_state))
                } else {
                    None
                }
            });
            if let Some(tip) = tip_opt {
                modify_tray_icon(self.hwnd, h, &tip);
            }
            if let Some(old) = self.tray_icon.replace(h) {
                unsafe {
                    let _ = DestroyIcon(old);
                }
            }
        }
    }

    /// Global physical left mouse button state (`GetAsyncKeyState(VK_LBUTTON)`).
    pub fn global_left_button_down() -> bool {
        unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0 }
    }

    /// True if a left button press originated on this cat window and has not ended yet.
    pub fn has_active_press(&self) -> bool {
        let key = self.hwnd.0 as isize;
        STATE.with(|s| {
            s.borrow()
                .windows
                .get(&key)
                .map(|e| e.mouse_down)
                .unwrap_or(false)
        })
    }

    /// Synchronize shared tray menu checkmark state and refresh tray tooltip when names change.
    pub fn sync_menu_state(menu_state: TrayMenuState) {
        let tip_update = STATE.with(|s| {
            let mut st = s.borrow_mut();
            let old_tip = format_tray_tip(&st.menu_state);
            let new_tip = format_tray_tip(&menu_state);
            st.menu_state = menu_state;
            if st.tray_alive && st.primary_hwnd != 0 && new_tip != old_tip {
                Some((st.primary_hwnd, new_tip))
            } else {
                None
            }
        });
        if let Some((raw_hwnd, tip)) = tip_update {
            modify_tray_tip(HWND(raw_hwnd as *mut c_void), &tip);
        }
    }

    /// Returns `true` only once a press on this window promotes into a real drag
    /// (`> 5px` moved OR held `>= 240ms`), leaving short taps as `PlatformEvent::Click`.
    pub fn is_mouse_dragging(&self) -> bool {
        let key = self.hwnd.0 as isize;
        let phys_down = unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0 };
        let has_capture = unsafe { GetCapture() == self.hwnd };
        let mut cur_pt = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut cur_pt);
        }
        let (dragging, should_release) = STATE.with(|s| {
            let mut st = s.borrow_mut();
            let Some(entry) = st.windows.get_mut(&key) else {
                return (false, false);
            };
            if !entry.mouse_down {
                return (false, false);
            }
            let held_ms = entry
                .mouse_down_at
                .map(|t| t.elapsed().as_millis())
                .unwrap_or(0);
            if !phys_down {
                // Clear both promoted drags and stale unpromoted presses whose WM_LBUTTONUP
                // was missed (click window elapsed or capture already lost), while leaving
                // fresh < CLICK_MAX_MS taps intact so their queued WM_LBUTTONUP emits Click.
                if entry.drag_promoted || held_ms >= CLICK_MAX_MS || !has_capture {
                    entry.mouse_down = false;
                    entry.drag_promoted = false;
                    entry.mouse_down_at = None;
                    return (false, has_capture);
                }
                return (false, false);
            }
            if !entry.drag_promoted {
                let dx = (cur_pt.x - entry.mouse_down_pos.x).abs();
                let dy = (cur_pt.y - entry.mouse_down_pos.y).abs();
                if dx > CLICK_MAX_DIST_PX || dy > CLICK_MAX_DIST_PX || held_ms >= CLICK_MAX_MS {
                    entry.drag_promoted = true;
                }
            }
            (entry.drag_promoted, false)
        });
        // Never call ReleaseCapture() while holding STATE.borrow_mut(): it synchronously
        // dispatches WM_CAPTURECHANGED into wnd_proc!
        if should_release && unsafe { GetCapture() == self.hwnd } {
            unsafe {
                let _ = ReleaseCapture();
            }
        }
        dragging
    }

    pub fn screen_to_local(&self, screen_pos: Vec2) -> Vec2 {
        Vec2::new(
            screen_pos.x - self.pos_x as f32,
            screen_pos.y - self.pos_y as f32,
        )
    }

    /// Drain events queued specifically for this window since the last frame.
    pub fn drain_events(&mut self) -> Vec<PlatformEvent> {
        let key = self.hwnd.0 as isize;
        STATE.with(|s| {
            let mut st = s.borrow_mut();
            if let Some(entry) = st.windows.get_mut(&key) {
                self.dpi_scale = entry.dpi_scale;
                core::mem::take(&mut entry.pending_events)
            } else {
                Vec::new()
            }
        })
    }
}

impl Drop for OverlayWindow {
    fn drop(&mut self) {
        let key = self.hwnd.0 as isize;
        if self.has_tray {
            let should_remove = STATE.with(|s| {
                let mut st = s.borrow_mut();
                let was_alive = st.tray_alive;
                st.tray_alive = false;
                was_alive
            });
            if should_remove {
                remove_tray_icon(self.hwnd);
            }
        }
        STATE.with(|s| {
            let mut st = s.borrow_mut();
            st.windows.remove(&key);
            if st.primary_hwnd == key {
                st.primary_hwnd = 0;
            }
        });
        // Release software DIB & DirectComposition COM references BEFORE destroying the target HWND,
        // and destroy HICON handles AFTER DestroyWindow so no live window references them.
        self.release_software_surface();
        self.dcomp_target.take();
        self.dcomp_visual.take();
        self.dcomp_device.take();
        self.dcomp_desktop.take();
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
        if let Some(icon) = self.tray_icon.take() {
            unsafe {
                let _ = DestroyIcon(icon);
            }
        }
        if let Some(icon) = self.big_icon.take() {
            unsafe {
                let _ = DestroyIcon(icon);
            }
        }
        if let Some(icon) = self.small_icon.take() {
            unsafe {
                let _ = DestroyIcon(icon);
            }
        }
    }
}

const HWND_TOPMOST_VAL: HWND = HWND(-1isize as *mut c_void);

fn fill_tip(buf: &mut [u16; 128], text: &str) {
    buf.fill(0);
    for (i, u) in text.encode_utf16().take(127).enumerate() {
        buf[i] = u;
    }
}

fn format_tray_tip(ms: &TrayMenuState) -> String {
    let primary = sanitize_cat_name(&ms.primary_name, DEFAULT_PRIMARY_NAME);
    if ms.dual_cat_enabled {
        let partner = sanitize_cat_name(&ms.partner_name, DEFAULT_PARTNER_NAME);
        format!("DeskMew 2.0 · {primary} & {partner}")
    } else {
        format!("DeskMew 2.0 · {primary}")
    }
}

fn add_tray_icon(hwnd: HWND, hicon: HICON, tip: &str) -> bool {
    let mut nid = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_UID,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: WM_TRAY_ICON,
        hIcon: hicon,
        ..Default::default()
    };
    fill_tip(&mut nid.szTip, tip);
    unsafe { Shell_NotifyIconW(NIM_ADD, &nid).as_bool() }
}

fn modify_tray_icon(hwnd: HWND, hicon: HICON, tip: &str) {
    let mut nid = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_UID,
        uFlags: NIF_ICON | NIF_TIP,
        hIcon: hicon,
        ..Default::default()
    };
    fill_tip(&mut nid.szTip, tip);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
    }
}

fn modify_tray_tip(hwnd: HWND, tip: &str) {
    let mut nid = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_UID,
        uFlags: NIF_TIP,
        ..Default::default()
    };
    fill_tip(&mut nid.szTip, tip);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
    }
}

fn remove_tray_icon(hwnd: HWND) {
    let nid = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_UID,
        ..Default::default()
    };
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

fn push_to_primary(ev: PlatformEvent) {
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        let target = st.primary_hwnd;
        if let Some(entry) = st.windows.get_mut(&target) {
            entry.pending_events.push(ev);
        }
    });
}

fn wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(core::iter::once(0)).collect()
}

/// Keeps active overlay HWNDs pinned to the topmost band even when the cat bed is hidden.
pub fn raise_topmost_hwnds(hwnds: &[isize]) {
    unsafe {
        for &raw in hwnds {
            if raw != 0 {
                let _ = SetWindowPos(
                    HWND(raw as *mut c_void),
                    HWND_TOPMOST_VAL,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
    }
}

/// Opens a file path (e.g. `catcursor-v2.log`) or directory with the default Windows application.
pub fn open_file_in_shell(path: &std::path::Path) {
    open_url_in_shell(&path.to_string_lossy());
}

/// Opens a URL, file path, or folder with Windows `ShellExecuteW("open", ...)`.
pub fn open_url_in_shell(target: &str) {
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: *mut c_void,
            lp_operation: *const u16,
            lp_file: *const u16,
            lp_parameters: *const u16,
            lp_directory: *const u16,
            n_show_cmd: i32,
        ) -> isize;
    }
    let op = wide_z("open");
    let file = wide_z(target);
    unsafe {
        let _ = ShellExecuteW(
            core::ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            core::ptr::null(),
            core::ptr::null(),
            1, // SW_SHOWNORMAL
        );
    }
}

fn tray_skin_label(skin: CatSkin, zh: bool) -> &'static str {
    match skin {
        CatSkin::Siamese => if zh { "暹罗猫" } else { "Siamese" },
        CatSkin::SmokyTabby => if zh { "黑烟狸花" } else { "Smoky Tabby" },
    }
}

fn tray_personality_label(p: CatPersonality, zh: bool) -> &'static str {
    if zh {
        p.display_name_zh()
    } else {
        match p {
            CatPersonality::Tsundere => "Aloof Boss",
            CatPersonality::Curious => "Curious",
            CatPersonality::Clingy => "Clingy",
            CatPersonality::Lazy => "Lazy Loaf",
            CatPersonality::Playful => "Zoomies",
        }
    }
}

fn tray_accessory_label(acc: CatAccessory, zh: bool) -> &'static str {
    if zh {
        match acc {
            CatAccessory::None => "无配饰",
            CatAccessory::BellCollar => "铃铛项圈",
            CatAccessory::Scarf => "条纹围巾",
            CatAccessory::Sunglasses => "酷炫墨镜",
            CatAccessory::PinkBow => "粉色蝴蝶结",
            CatAccessory::Tangerine => "头顶小橘子",
            CatAccessory::Crown => "主子皇冠",
            CatAccessory::Headphones => "头戴耳机",
            CatAccessory::Glasses => "小黑框眼镜",
            CatAccessory::Beret => "奶油贝雷帽",
            CatAccessory::Hairclip => "草莓发夹",
        }
    } else {
        match acc {
            CatAccessory::None => "None",
            CatAccessory::BellCollar => "Bell Collar",
            CatAccessory::Scarf => "Mint Scarf",
            CatAccessory::Sunglasses => "Aviator Shades",
            CatAccessory::PinkBow => "Sakura Bow",
            CatAccessory::Tangerine => "Mini Tangerine",
            CatAccessory::Crown => "Royal Crown",
            CatAccessory::Headphones => "Headphones",
            CatAccessory::Glasses => "Scholar Glasses",
            CatAccessory::Beret => "Cream Beret",
            CatAccessory::Hairclip => "Strawberry Clip",
        }
    }
}

unsafe fn append_menu_str(menu: HMENU, id: usize, text: &str) {
    let wz = wide_z(text);
    let _ = AppendMenuW(menu, MF_STRING, id, PCWSTR(wz.as_ptr()));
}

unsafe fn append_menu_grayed_str(menu: HMENU, id: usize, text: &str) {
    let wz = wide_z(text);
    let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, id, PCWSTR(wz.as_ptr()));
}

unsafe fn append_menu_popup(menu: HMENU, sub: HMENU, text: &str) {
    let wz = wide_z(text);
    let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, PCWSTR(wz.as_ptr()));
}

unsafe fn build_slot_submenu(
    slot: usize,
    cfg: CatMenuSlot,
    unlocked_accessories: &[bool; 11],
    zh: bool,
) -> windows::core::Result<HMENU> {
    let sub = CreatePopupMenu()?;
    let base = CMD_SLOT_BASE + slot * CMD_SLOT_STRIDE;

    for (idx, skin) in CatSkin::all().iter().enumerate() {
        let id = base + idx;
        append_menu_str(sub, id, tray_skin_label(*skin, zh));
        let _ = CheckMenuItem(
            sub,
            id as u32,
            if cfg.skin == *skin { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
        );
    }
    let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());

    for (idx, p) in CatPersonality::all().iter().enumerate() {
        let id = base + 10 + idx;
        append_menu_str(sub, id, tray_personality_label(*p, zh));
        let _ = CheckMenuItem(
            sub,
            id as u32,
            if cfg.personality == *p { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
        );
    }
    let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());

    for (idx, acc) in CatAccessory::all().iter().enumerate() {
        let id = base + 20 + idx;
        let price = accessory_price(*acc);
        let unlocked = price == 0 || unlocked_accessories.get(idx).copied().unwrap_or(false);
        let name = tray_accessory_label(*acc, zh);
        let text = if !unlocked && price > 0 {
            format!("{name} ({price} 🐟)")
        } else {
            name.to_string()
        };
        append_menu_str(sub, id, &text);
        let _ = CheckMenuItem(
            sub,
            id as u32,
            if cfg.accessory == *acc { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
        );
    }

    Ok(sub)
}

unsafe fn show_context_menu(hwnd: HWND) {
    let Ok(menu): windows::core::Result<HMENU> = CreatePopupMenu() else {
        return;
    };
    let ms = STATE.with(|s| s.borrow().menu_state.clone());
    let zh = ms.is_chinese;
    let t = |zh_s: &'static str, en_s: &'static str| if zh { zh_s } else { en_s };

    append_menu_str(menu, CMD_OPEN_SETTINGS, t("⚙️ 打开设置...", "⚙️ Open Settings..."));
    append_menu_str(
        menu,
        CMD_TOGGLE_CLICK_THROUGH,
        t("🖱️ 鼠标穿透（绝不挡鼠标）", "🖱️ Full Click-Through"),
    );
    let _ = CheckMenuItem(
        menu,
        CMD_TOGGLE_CLICK_THROUGH as u32,
        if ms.full_click_through { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
    );
    append_menu_str(
        menu,
        CMD_TOGGLE_PAUSE,
        if ms.paused {
            t("▶️ 恢复显示", "▶️ Show Cat")
        } else {
            t("⏸️ 暂停隐藏", "⏸️ Pause / Hide")
        },
    );
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

    if let Ok(toy_sub) = CreatePopupMenu() {
        let treat_lbl = if zh {
            format!("喂一根猫条 (2🐟 · 余{}🐟)", ms.fish_count)
        } else {
            format!("Feed Treat Stick (2🐟 · {}🐟 left)", ms.fish_count)
        };
        append_menu_str(toy_sub, CMD_TOY_TREAT, &treat_lbl);
        let _ = CheckMenuItem(
            toy_sub,
            CMD_TOY_TREAT as u32,
            if ms.treat_active { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
        );
        append_menu_str(toy_sub, CMD_TOY_LASER, t("激光笔", "Laser Pointer"));
        let _ = CheckMenuItem(
            toy_sub,
            CMD_TOY_LASER as u32,
            if ms.laser_active { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
        );
        append_menu_str(toy_sub, CMD_TOY_YARN, t("毛线球", "Yarn Ball"));
        let _ = CheckMenuItem(
            toy_sub,
            CMD_TOY_YARN as u32,
            if ms.yarn_active { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
        );
        append_menu_str(
            toy_sub,
            CMD_TOY_FISH_TUG,
            t("金色大鱼干拔河", "Golden Fish Tug-of-War"),
        );
        let _ = CheckMenuItem(
            toy_sub,
            CMD_TOY_FISH_TUG as u32,
            if ms.fish_tug_active { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
        );
        append_menu_str(
            toy_sub,
            CMD_TOY_SCREEN_GLASS,
            if ms.screen_glass_active {
                t("🐾 关闭贴贴屏幕", "🐾 Dismiss Press to Screen")
            } else {
                t("🐾 贴贴屏幕", "🐾 Press to Screen")
            },
        );
        append_menu_str(toy_sub, CMD_TOY_SPIDER, t("蜘蛛猫爬墙翻正", "Spider Wall Climb"));
        let _ = CheckMenuItem(
            toy_sub,
            CMD_TOY_SPIDER as u32,
            if ms.spider_active { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
        );
        append_menu_popup(menu, toy_sub, t("🧸 逗猫玩具", "🧸 Cat Toys"));
    }

    if let Ok(focus_sub) = CreatePopupMenu() {
        if ms.focus_active {
            let status_lbl = if zh {
                format!("🍅 专注中 · 剩余 {} 分钟", ms.focus_remaining_mins)
            } else {
                format!("🍅 Focusing · {} min left", ms.focus_remaining_mins)
            };
            append_menu_grayed_str(focus_sub, CMD_FOCUS_STATUS, &status_lbl);
            append_menu_str(
                focus_sub,
                CMD_FOCUS_STOP,
                t("⏹️ 提前结束专注", "⏹️ Stop Focus Early"),
            );
        } else {
            append_menu_str(
                focus_sub,
                CMD_FOCUS_25,
                t("🍅 陪我专注 25 分钟", "🍅 Focus 25 min"),
            );
            append_menu_str(
                focus_sub,
                CMD_FOCUS_45,
                t("🍅 陪我专注 45 分钟", "🍅 Focus 45 min"),
            );
        }
        append_menu_popup(menu, focus_sub, t("🍅 陪我专注", "🍅 Focus Companion"));
    }

    append_menu_str(
        menu,
        CMD_TOGGLE_SUNBEAM,
        if ms.sunbeam_active {
            t("☀️ 收起阳光", "☀️ Put Away Sunbeam")
        } else {
            t("☀️ 洒一束阳光", "☀️ Summon Sunbeam")
        },
    );
    let _ = CheckMenuItem(
        menu,
        CMD_TOGGLE_SUNBEAM as u32,
        if ms.sunbeam_active { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
    );

    if let Ok(ai_sub) = CreatePopupMenu() {
        append_menu_str(
            ai_sub,
            CMD_TOGGLE_AI_MONITOR,
            t("启用本机 AI 感知", "Enable Local AI Awareness"),
        );
        let _ = CheckMenuItem(
            ai_sub,
            CMD_TOGGLE_AI_MONITOR as u32,
            if ms.ai_monitor_enabled { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
        );
        let _ = AppendMenuW(ai_sub, MF_SEPARATOR, 0, PCWSTR::null());
        append_menu_str(
            ai_sub,
            CMD_AI_PREVIEW_THINKING,
            t("🤔 体验：思考中", "🤔 Preview: Thinking"),
        );
        append_menu_str(
            ai_sub,
            CMD_AI_PREVIEW_CODING,
            t("⌨️ 体验：代敲代码", "⌨️ Preview: Coding"),
        );
        append_menu_str(
            ai_sub,
            CMD_AI_PREVIEW_DONE,
            t("🎉 体验：完工蹦跶", "🎉 Preview: Task Done"),
        );
        append_menu_str(
            ai_sub,
            CMD_AI_PREVIEW_APPROVAL,
            t("✋ 体验：卡审批提醒", "✋ Preview: Waiting Approval"),
        );
        append_menu_popup(menu, ai_sub, t("🤖 AI 搭子状态", "🤖 AI Co-Pilot Status"));
    }

    append_menu_str(menu, CMD_TOGGLE_DUAL, t("🐱 双猫模式", "🐱 Dual-Cat Mode"));
    let _ = CheckMenuItem(
        menu,
        CMD_TOGGLE_DUAL as u32,
        if ms.dual_cat_enabled { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
    );
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

    let primary_name = sanitize_cat_name(&ms.primary_name, DEFAULT_PRIMARY_NAME);
    let partner_name = sanitize_cat_name(&ms.partner_name, DEFAULT_PARTNER_NAME);
    let primary_title = if zh {
        format!("🐱 {}（{}）", primary_name, tray_skin_label(ms.slots[0].skin, true))
    } else {
        format!("🐱 {} ({})", primary_name, tray_skin_label(ms.slots[0].skin, false))
    };
    let partner_title = if zh {
        format!("🐱 {}（{}）", partner_name, tray_skin_label(ms.slots[1].skin, true))
    } else {
        format!("🐱 {} ({})", partner_name, tray_skin_label(ms.slots[1].skin, false))
    };
    if let Ok(primary_sub) = build_slot_submenu(0, ms.slots[0], &ms.unlocked_accessories, zh) {
        append_menu_popup(menu, primary_sub, &primary_title);
    }
    if let Ok(partner_sub) = build_slot_submenu(1, ms.slots[1], &ms.unlocked_accessories, zh) {
        append_menu_popup(menu, partner_sub, &partner_title);
    }

    if let Ok(preview_sub) = CreatePopupMenu() {
        append_menu_str(preview_sub, CMD_PREVIEW_KNEAD, t("前爪踩奶", "Kneading"));
        append_menu_str(preview_sub, CMD_PREVIEW_GROOM, t("舔爪洗脸", "Face Grooming"));
        append_menu_str(preview_sub, CMD_PREVIEW_STRETCH, t("液体猫大伸懒腰", "Big Stretch"));
        append_menu_str(preview_sub, CMD_PREVIEW_CHIN, t("挠下巴", "Chin Scratch"));
        append_menu_str(preview_sub, CMD_PREVIEW_SWAT, t("拍爪", "Paw Swat"));
        append_menu_str(preview_sub, CMD_PREVIEW_ROLL, t("滚轮翻滚", "Roll Over"));
        append_menu_str(preview_sub, CMD_PREVIEW_DIZZY, t("晕倒蚊香眼", "Dizzy"));
        append_menu_str(preview_sub, CMD_PREVIEW_FISH, t("嘴咬小鱼干", "Carry Mini Fish"));
        append_menu_popup(menu, preview_sub, t("🎭 动作预览", "🎭 Action Preview"));
    }

    if let Ok(scale_sub) = CreatePopupMenu() {
        append_menu_str(scale_sub, CMD_SCALE_MINI, "0.62×");
        append_menu_str(scale_sub, CMD_SCALE_SMALL, t("0.78× (默认)", "0.78× (Default)"));
        append_menu_str(scale_sub, CMD_SCALE_STD, "1.00×");
        append_menu_str(scale_sub, CMD_SCALE_LARGE, "1.25×");
        let _ = CheckMenuItem(
            scale_sub,
            CMD_SCALE_MINI as u32,
            if (ms.user_scale - 0.62).abs() < 0.05 { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
        );
        let _ = CheckMenuItem(
            scale_sub,
            CMD_SCALE_SMALL as u32,
            if (ms.user_scale - 0.78).abs() < 0.05 { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
        );
        let _ = CheckMenuItem(
            scale_sub,
            CMD_SCALE_STD as u32,
            if (ms.user_scale - 1.00).abs() < 0.05 { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
        );
        let _ = CheckMenuItem(
            scale_sub,
            CMD_SCALE_LARGE as u32,
            if (ms.user_scale - 1.25).abs() < 0.05 { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
        );
        append_menu_popup(menu, scale_sub, t("📐 尺寸缩放", "📐 Cat Size"));
    }

    if let Ok(bed_sub) = CreatePopupMenu() {
        append_menu_str(bed_sub, CMD_BED_TOGGLE, t("显示 3D 猫窝", "Show 3D Cat Bed"));
        let _ = CheckMenuItem(
            bed_sub,
            CMD_BED_TOGGLE as u32,
            if ms.cat_bed_enabled { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
        );
        append_menu_str(bed_sub, CMD_BED_WAKE_ALL, t("叫猫出窝", "Wake Cats from Bed"));
        let _ = AppendMenuW(bed_sub, MF_SEPARATOR, 0, PCWSTR::null());
        for (idx, skin) in CatBedSkin::ALL.iter().enumerate() {
            let label = match skin {
                CatBedSkin::CloudCushion => t("奶油云朵窝 (免费)", "Cloud Cushion Bed (Free)"),
                CatBedSkin::WoodTent => t("圆顶暖木帐篷 (10🐟)", "Warm Wood Tent (10🐟)"),
                CatBedSkin::FruitJelly => t("果冻橘子窝 (14🐟)", "Tangerine Jelly Bed (14🐟)"),
                CatBedSkin::CatTree => t("双层猫爬架 (20🐟)", "Mini 2-Tier Cat Tree (20🐟)"),
            };
            let id = CMD_BED_SKIN_BASE + idx;
            append_menu_str(bed_sub, id, label);
            let _ = CheckMenuItem(
                bed_sub,
                id as u32,
                if ms.cat_bed_skin == *skin { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
            );
        }
        let _ = AppendMenuW(bed_sub, MF_SEPARATOR, 0, PCWSTR::null());
        for (idx, (layout, label)) in [
            (CatBedLayout::Auto, t("房型：自动（跟随单双猫）", "Layout: Auto (Follow Cats)")),
            (CatBedLayout::Single, t("房型：单人间", "Layout: Single")),
            (CatBedLayout::Double, t("房型：双人间", "Layout: Double")),
        ]
        .iter()
        .enumerate()
        {
            let id = CMD_BED_LAYOUT_BASE + idx;
            append_menu_str(bed_sub, id, label);
            let _ = CheckMenuItem(
                bed_sub,
                id as u32,
                if ms.cat_bed_layout == *layout { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
            );
        }
        append_menu_popup(menu, bed_sub, t("🛏️ 3D 猫窝", "🛏️ 3D Cat Bed"));
    }

    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    append_menu_str(menu, CMD_TOGGLE_WINDOW_PERCH, t("🪟 窗沿落脚", "🪟 Window Perching"));
    let _ = CheckMenuItem(
        menu,
        CMD_TOGGLE_WINDOW_PERCH as u32,
        if ms.window_perch_enabled { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
    );
    append_menu_str(menu, CMD_TOGGLE_AUTOHIDE_FS, t("📺 全屏自动隐身", "📺 Auto-Hide in Fullscreen"));
    let _ = CheckMenuItem(
        menu,
        CMD_TOGGLE_AUTOHIDE_FS as u32,
        if ms.autohide_fullscreen { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
    );
    append_menu_str(menu, CMD_TOGGLE_SOUND, t("🔊 音效开关", "🔊 Sound Effects"));
    let _ = CheckMenuItem(
        menu,
        CMD_TOGGLE_SOUND as u32,
        if ms.sound_enabled { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
    );
    append_menu_str(menu, CMD_OPEN_LOG, t("📄 打开运行日志", "📄 Open Log File"));
    append_menu_str(menu, CMD_CHECK_UPDATE, t("🔄 检查更新", "🔄 Check for Updates"));
    append_menu_str(menu, CMD_OPEN_ABOUT, t("ℹ️ 关于 DeskMew", "ℹ️ About DeskMew"));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    append_menu_str(menu, CMD_EXIT, t("退出 DeskMew 2.0", "Quit DeskMew 2.0"));

    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    let _ = SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(
        menu,
        TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
        pt.x,
        pt.y,
        0,
        hwnd,
        None,
    );
    let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
    let _ = DestroyMenu(menu);

    let id = cmd.0 as usize;
    let ev = match id {
        0 => None,
        CMD_OPEN_SETTINGS => Some(PlatformEvent::OpenSettings),
        CMD_OPEN_ABOUT => Some(PlatformEvent::OpenAbout),
        CMD_CHECK_UPDATE => Some(PlatformEvent::CheckUpdate),
        CMD_OPEN_LOG => Some(PlatformEvent::OpenLogFile),
        CMD_TOGGLE_PAUSE => Some(PlatformEvent::TogglePause),
        CMD_TOY_TREAT => Some(PlatformEvent::ToggleTreatStick),
        CMD_TOY_LASER => Some(PlatformEvent::ToggleLaserPointer),
        CMD_TOY_YARN => Some(PlatformEvent::ToggleYarnBall),
        CMD_TOY_FISH_TUG => Some(PlatformEvent::ToggleFishTug),
        CMD_TOY_SCREEN_GLASS => Some(PlatformEvent::ToggleScreenGlass),
        CMD_TOY_SPIDER => Some(PlatformEvent::TriggerSpiderRighting),
        CMD_FOCUS_25 => Some(PlatformEvent::StartFocus(25)),
        CMD_FOCUS_45 => Some(PlatformEvent::StartFocus(45)),
        CMD_FOCUS_STOP => Some(PlatformEvent::StopFocus),
        CMD_TOGGLE_SUNBEAM => Some(PlatformEvent::ToggleSunbeam),
        CMD_TOGGLE_AI_MONITOR => Some(PlatformEvent::ToggleAiMonitor),
        CMD_AI_PREVIEW_THINKING => Some(PlatformEvent::PreviewAiStatus(1)),
        CMD_AI_PREVIEW_CODING => Some(PlatformEvent::PreviewAiStatus(2)),
        CMD_AI_PREVIEW_DONE => Some(PlatformEvent::PreviewAiStatus(3)),
        CMD_AI_PREVIEW_APPROVAL => Some(PlatformEvent::PreviewAiStatus(4)),
        CMD_TOGGLE_DUAL => Some(PlatformEvent::ToggleDualCat),
        CMD_TOGGLE_SOUND => Some(PlatformEvent::ToggleSound),
        CMD_TOGGLE_CLICK_THROUGH => Some(PlatformEvent::ToggleClickThrough),
        CMD_TOGGLE_WINDOW_PERCH => Some(PlatformEvent::ToggleWindowPerch),
        CMD_TOGGLE_AUTOHIDE_FS => Some(PlatformEvent::ToggleAutohideFullscreen),
        CMD_BED_TOGGLE => Some(PlatformEvent::ToggleCatBed),
        CMD_BED_WAKE_ALL => Some(PlatformEvent::WakeAllCatsFromBed),
        id if (CMD_BED_SKIN_BASE..CMD_BED_SKIN_BASE + 4).contains(&id) => {
            Some(PlatformEvent::SetCatBedSkin(CatBedSkin::ALL[id - CMD_BED_SKIN_BASE]))
        }
        CMD_BED_LAYOUT_BASE => Some(PlatformEvent::SetCatBedLayout(CatBedLayout::Auto)),
        id if id == CMD_BED_LAYOUT_BASE + 1 => Some(PlatformEvent::SetCatBedLayout(CatBedLayout::Single)),
        id if id == CMD_BED_LAYOUT_BASE + 2 => Some(PlatformEvent::SetCatBedLayout(CatBedLayout::Double)),
        CMD_PREVIEW_KNEAD => Some(PlatformEvent::PreviewAction(CatAction::Kneading)),
        CMD_PREVIEW_GROOM => Some(PlatformEvent::PreviewAction(CatAction::FaceGrooming)),
        CMD_PREVIEW_STRETCH => Some(PlatformEvent::PreviewAction(CatAction::BigStretch)),
        CMD_PREVIEW_CHIN => Some(PlatformEvent::PreviewAction(CatAction::ChinScratch)),
        CMD_PREVIEW_SWAT => Some(PlatformEvent::PreviewAction(CatAction::PawSwat)),
        CMD_PREVIEW_ROLL => Some(PlatformEvent::PreviewAction(CatAction::Roll)),
        CMD_PREVIEW_DIZZY => Some(PlatformEvent::PreviewAction(CatAction::Dizzy)),
        CMD_PREVIEW_FISH => Some(PlatformEvent::PreviewMouthFish),
        CMD_SCALE_MINI => Some(PlatformEvent::SetScale(0.62)),
        CMD_SCALE_SMALL => Some(PlatformEvent::SetScale(0.78)),
        CMD_SCALE_STD => Some(PlatformEvent::SetScale(1.00)),
        CMD_SCALE_LARGE => Some(PlatformEvent::SetScale(1.25)),
        CMD_EXIT => Some(PlatformEvent::Exit),
        _ if id >= CMD_SLOT_BASE && id < CMD_SLOT_BASE + CMD_SLOT_STRIDE * 2 => {
            let slot = (id - CMD_SLOT_BASE) / CMD_SLOT_STRIDE;
            let offset = (id - CMD_SLOT_BASE) % CMD_SLOT_STRIDE;
            let skins = CatSkin::all();
            let personalities = CatPersonality::all();
            let accessories = CatAccessory::all();
            if offset < skins.len() {
                Some(PlatformEvent::SetSlotSkin {
                    slot,
                    skin: skins[offset],
                })
            } else if offset >= 10 && offset < 10 + personalities.len() {
                Some(PlatformEvent::SetSlotPersonality {
                    slot,
                    personality: personalities[offset - 10],
                })
            } else if offset >= 20 && offset < 20 + accessories.len() {
                Some(PlatformEvent::SetSlotAccessory {
                    slot,
                    accessory: accessories[offset - 20],
                })
            } else {
                None
            }
        }
        _ => None,
    };

    if let Some(e) = ev {
        push_to_primary(e);
    }
}

fn is_window_cloaked(hwnd: HWND) -> bool {
    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmGetWindowAttribute(
            hwnd: *mut c_void,
            dw_attribute: u32,
            pv_attribute: *mut c_void,
            cb_attribute: u32,
        ) -> i32;
    }
    const DWMWA_CLOAKED: u32 = 14;
    let mut cloaked: u32 = 0;
    let hr = unsafe {
        DwmGetWindowAttribute(
            hwnd.0,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32) as *mut c_void,
            size_of::<u32>() as u32,
        )
    };
    hr == 0 && cloaked != 0
}

struct WheelTargetCtx {
    pt: POINT,
    self_pid: u32,
    target: Option<HWND>,
}

unsafe extern "system" fn wheel_find_window_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if lparam.0 == 0 {
        return BOOL(0);
    }
    let ctx = &mut *(lparam.0 as *mut WheelTargetCtx);
    if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
        return BOOL(1);
    }
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 || pid == ctx.self_pid {
        return BOOL(1);
    }
    let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
    if (ex_style & WS_EX_TRANSPARENT.0) != 0 {
        return BOOL(1);
    }
    if is_window_cloaked(hwnd) {
        return BOOL(1);
    }
    let mut rc = RECT::default();
    if GetWindowRect(hwnd, &mut rc).is_ok()
        && ctx.pt.x >= rc.left
        && ctx.pt.x < rc.right
        && ctx.pt.y >= rc.top
        && ctx.pt.y < rc.bottom
    {
        ctx.target = Some(hwnd);
        return BOOL(0);
    }
    BOOL(1)
}

/// Safely forwards a `WM_MOUSEWHEEL` received by a parentless `WS_POPUP` cat overlay window
/// to the nearest visible window belonging to a **different process** directly underneath
/// the cursor. Never posts back to our own process PID, eliminating any self-loop risk.
unsafe fn forward_mouse_wheel_to_window_below(wparam: WPARAM, lparam: LPARAM) {
    #[link(name = "user32")]
    extern "system" {
        fn ChildWindowFromPointEx(hwnd: *mut c_void, pt: POINT, flags: u32) -> *mut c_void;
    }
    const CWP_SKIPINVISIBLE: u32 = 0x0001;
    const CWP_SKIPDISABLED: u32 = 0x0002;
    const CWP_SKIPTRANSPARENT: u32 = 0x0004;

    let mut pt = POINT::default();
    if GetCursorPos(&mut pt).is_err() {
        pt.x = (lparam.0 & 0xFFFF) as u16 as i16 as i32;
        pt.y = ((lparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32;
    }

    let self_pid = GetCurrentProcessId();
    let mut ctx = WheelTargetCtx {
        pt,
        self_pid,
        target: None,
    };
    let _ = EnumWindows(
        Some(wheel_find_window_cb),
        LPARAM((&mut ctx as *mut WheelTargetCtx) as isize),
    );

    let Some(mut target) = ctx.target else {
        return;
    };

    // Descend into the deepest visible, enabled, non-transparent child control under cursor.
    for _ in 0..16 {
        let mut client_pt = pt;
        if !ScreenToClient(target, &mut client_pt).as_bool() {
            break;
        }
        let child_raw = ChildWindowFromPointEx(
            target.0,
            client_pt,
            CWP_SKIPINVISIBLE | CWP_SKIPDISABLED | CWP_SKIPTRANSPARENT,
        );
        if child_raw.is_null() || child_raw == target.0 {
            break;
        }
        target = HWND(child_raw);
    }

    // Strict anti-loop guard: only post to a non-zero PID strictly different from ours.
    let mut target_pid: u32 = 0;
    GetWindowThreadProcessId(target, Some(&mut target_pid));
    if target_pid != 0 && target_pid != self_pid {
        let _ = PostMessageW(target, WM_MOUSEWHEEL, wparam, lparam);
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let key = hwnd.0 as isize;
    match msg {
        WM_NCHITTEST => {
            let transparent = STATE.with(|s| {
                s.borrow()
                    .windows
                    .get(&key)
                    .map(|e| e.click_through)
                    .unwrap_or(true)
            });
            if transparent {
                LRESULT(HTTRANSPARENT as isize)
            } else {
                LRESULT(HTCLIENT as isize)
            }
        }
        WM_LBUTTONDOWN => {
            let _ = SetCapture(hwnd);
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            STATE.with(|s| {
                if let Some(entry) = s.borrow_mut().windows.get_mut(&key) {
                    entry.mouse_down = true;
                    entry.mouse_down_pos = pt;
                    entry.mouse_down_at = Some(Instant::now());
                    entry.drag_promoted = false;
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            STATE.with(|s| {
                if let Some(entry) = s.borrow_mut().windows.get_mut(&key) {
                    if entry.mouse_down && !entry.drag_promoted {
                        let dx = (pt.x - entry.mouse_down_pos.x).abs();
                        let dy = (pt.y - entry.mouse_down_pos.y).abs();
                        let elapsed_ms = entry
                            .mouse_down_at
                            .map(|t| t.elapsed().as_millis())
                            .unwrap_or(999);
                        if dx <= CLICK_MAX_DIST_PX && dy <= CLICK_MAX_DIST_PX && elapsed_ms < CLICK_MAX_MS {
                            entry.pending_events.push(PlatformEvent::Click);
                        }
                    }
                    entry.mouse_down = false;
                    entry.drag_promoted = false;
                    entry.mouse_down_at = None;
                }
            });
            if GetCapture() == hwnd {
                let _ = ReleaseCapture();
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            STATE.with(|s| {
                if let Some(entry) = s.borrow_mut().windows.get_mut(&key) {
                    entry.mouse_down = false;
                    entry.drag_promoted = false;
                    entry.mouse_down_at = None;
                }
            });
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let raw_wheel_active = STATE.with(|s| {
                s.borrow()
                    .windows
                    .values()
                    .any(|w| w.raw_mouse_registered)
            });
            if raw_wheel_active {
                forward_mouse_wheel_to_window_below(wparam, lparam);
                return LRESULT(0);
            }
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
            STATE.with(|s| {
                if let Some(entry) = s.borrow_mut().windows.get_mut(&key) {
                    entry.pending_events.push(PlatformEvent::Wheel(delta));
                }
            });
            forward_mouse_wheel_to_window_below(wparam, lparam);
            LRESULT(0)
        }
        WM_INPUT => {
            let maybe_ev = STATE.with(|s| {
                let mut st = s.borrow_mut();
                let entry = st.windows.get_mut(&key)?;
                let mon = entry.raw_keyboard.as_mut()?;
                mon.handle_wm_input(lparam.0)
            });
            if let Some(kev) = maybe_ev {
                STATE.with(|s| {
                    if let Some(entry) = s.borrow_mut().windows.get_mut(&key) {
                        entry.pending_events.push(PlatformEvent::RawKey(kev));
                    }
                });
            } else if let Some(wev) = cat_sense::input::parse_wm_input_mouse_wheel(lparam.0) {
                STATE.with(|s| {
                    if let Some(entry) = s.borrow_mut().windows.get_mut(&key) {
                        entry
                            .pending_events
                            .push(PlatformEvent::GlobalWheel(wev.delta));
                    }
                });
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_DPICHANGED => {
            let new_dpi = (wparam.0 & 0xFFFF) as u32;
            let scale = if new_dpi == 0 {
                1.0
            } else {
                (new_dpi as f32 / 96.0).max(0.75)
            };
            STATE.with(|s| {
                if let Some(entry) = s.borrow_mut().windows.get_mut(&key) {
                    entry.dpi_scale = scale;
                    entry.pending_events.push(PlatformEvent::DpiChanged(scale));
                }
            });
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            show_context_menu(hwnd);
            LRESULT(0)
        }
        WM_TRAY_ICON => {
            let ev_code = (lparam.0 & 0xFFFF) as u32;
            if ev_code == WM_LBUTTONUP || ev_code == WM_LBUTTONDBLCLK {
                let should_emit = STATE.with(|s| {
                    let mut st = s.borrow_mut();
                    let now = Instant::now();
                    if st
                        .last_tray_open_at
                        .map(|t| now.duration_since(t).as_millis() < 350)
                        .unwrap_or(false)
                    {
                        false
                    } else {
                        st.last_tray_open_at = Some(now);
                        true
                    }
                });
                if should_emit {
                    push_to_primary(PlatformEvent::OpenSettings);
                }
            } else if ev_code == WM_RBUTTONUP {
                show_context_menu(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            let is_tray_win = STATE.with(|s| {
                let mut st = s.borrow_mut();
                let flag = st.windows.get(&key).map(|e| e.has_tray).unwrap_or(false);
                if flag {
                    let was_alive = st.tray_alive;
                    st.tray_alive = false;
                    st.quit_requested = true;
                    return was_alive;
                }
                false
            });
            if is_tray_win {
                remove_tray_icon(hwnd);
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        _ => {
            let activate_msg = single_instance_activate_msg();
            if activate_msg != 0 && msg == activate_msg {
                push_to_primary(PlatformEvent::OpenSettings);
                return LRESULT(1);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_state_defaults_and_11_accessories_labels() {
        let ms = TrayMenuState::default();
        assert_eq!(ms.primary_name, DEFAULT_PRIMARY_NAME);
        assert_eq!(ms.partner_name, DEFAULT_PARTNER_NAME);
        assert_eq!(ms.unlocked_accessories.len(), CatAccessory::all().len());
        assert!(!ms.focus_active);
        assert_eq!(ms.focus_remaining_mins, 0);
        assert!(!ms.sunbeam_active);
        assert!(ms.ai_monitor_enabled);

        assert_eq!(tray_skin_label(CatSkin::SmokyTabby, true), "黑烟狸花");
        assert_eq!(tray_accessory_label(CatAccessory::Glasses, true), "小黑框眼镜");
        assert_eq!(tray_accessory_label(CatAccessory::Beret, true), "奶油贝雷帽");
        assert_eq!(tray_accessory_label(CatAccessory::Hairclip, true), "草莓发夹");

        assert_eq!(format_tray_tip(&ms), "DeskMew 2.0 · 旺仔");
        let mut dual = ms.clone();
        dual.dual_cat_enabled = true;
        assert_eq!(format_tray_tip(&dual), "DeskMew 2.0 · 旺仔 & 十四");
    }
}
