//! Two-layer 3D SDF Cat Bed overlay window + native Win32 quick toybox menu.
//!
//! 1:1 Rust/Win32 port of v1 `src/CatBoxForm.cs` and `CatOverlayForm.ShowCatBedMenu` /
//! `SyncCatBoxZOrder`:
//! - **Back layer (`back_hwnd`)**: `WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`
//!   updated via `UpdateLayeredWindow` with a 32bpp premultiplied BGRA DIB.
//!   Transparent (`Alpha == 0`) pixels are naturally click-through; solid bed pixels handle:
//!   - Horizontal drag along the taskbar work-area bottom (`> 6px` threshold, `x_ratio ∈ [0.04, 0.96]`)
//!   - Short tap (`<= 6px`) → `CatBedEvent::Poked { click_x, click_y }` (wobble + 0.28s pink paw-swipe)
//!   - Double click → `CatBedEvent::DoubleClicked` (wake all cats inside)
//!   - Right click → native Win32「桌面快捷玩具盒」popup menu (strict v1 parity)
//! - **Front layer (`front_hwnd`)**: **permanently `WS_EX_TRANSPARENT`** (100% click-through),
//!   composites `front_rgba` (front rim / cave lip), lightning pink paw-swipe, magnetic amplification,
//!   and optional cozy mini night-lamp so cats sit realistically sandwiched between back & front.
//! - **Decoupled from `cat-render`**: accepts premultiplied RGBA8 pixel slices via
//!   [`CatBedWindow::set_baked_layers`].
//! - **Zero idle redraws & zero GDI leaks**: calls `UpdateLayeredWindow` only when layers,
//!   animations, or throttled night-lamp frames change; releases all DIB/HDC/HWND handles in `Drop`.
//! - **Pure Win32 FFI** (matching `settings.rs`), zero extra Cargo dependencies.

use core::f32::consts::PI;
use core::ffi::c_void;
use core::mem::size_of;
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Instant;

use cat_core::persistence::{CatBedLayout, CatBedSkin, TREAT_STICK_COST};

// =============================================================================
// Public constants & data types
// =============================================================================

/// Minimum allowed horizontal normalized anchor along the work-area bottom.
pub const MIN_X_RATIO: f32 = 0.04;
/// Maximum allowed horizontal normalized anchor along the work-area bottom.
pub const MAX_X_RATIO: f32 = 0.96;
/// Minimum supported bed scale factor.
pub const MIN_BED_SCALE: f32 = 0.50;
/// Maximum supported bed scale factor (aligned with `cat_bed_baker::SCALE_MAX` for 200%+ HiDPI).
pub const MAX_BED_SCALE: f32 = 2.50;
/// Safe upper bound per canvas axis matching `cat_bed_baker::MAX_BAKE_CANVAS_DIM`.
const MAX_CANVAS_DIM: u32 = 1024;
/// Pointer movement threshold (px) distinguishing a drag from a poke tap.
pub const DRAG_THRESHOLD_PX: i32 = 6;
/// Software double-click detection window (ms), matching v1 `CatBoxForm.cs`.
pub const DOUBLE_CLICK_MS: u128 = 360;
/// Default poke wobble duration (s).
pub const DEFAULT_WOBBLE_DURATION: f32 = 0.45;
/// Default cozy squeeze bulge duration (s).
pub const DEFAULT_BULGE_DURATION: f32 = 0.72;
/// Lightning pink paw-swipe duration (s).
pub const PAW_SWIPE_DURATION: f32 = 0.28;

const ELEV_RAD: f32 = 24.0 * PI / 180.0;
const CANVAS_BOTTOM_MARGIN: f32 = 28.0;
const CAT_FOOT_PLANE_OFFSET: f32 = 32.0;
const BASE_DRAG_GUARD_OFFSET: f32 = 20.0;
const NIGHT_THRESHOLD: f32 = 0.35;
const NIGHT_FRAME_INTERVAL: f32 = 0.085;
const MAGNET_EPS: f32 = 0.004;
const SINK_EPS: f32 = 0.005;

/// Baked canvas geometry & seat anchor metrics mirrored from `cat_render::cat_bed_baker::BedGeometryMetrics`.
///
/// Keeps `cat-platform` decoupled from `cat-render` while ensuring screen-space cat seat
/// anchors align 100% with the quantized baked texture dimensions and seat offsets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BakedBedMetrics {
    pub width: u32,
    pub height: u32,
    /// Quantized effective scale used during raymarch baking (`scale_bucket / 20.0`).
    pub scale: f32,
    /// Horizontal center of the sculpt inside the baked canvas (px).
    pub center_x: f32,
    /// Ground contact line (`y_world = 0`) inside the baked canvas (px from top).
    pub bottom_y: f32,
    /// Single-cat canvas-space foot-plane anchor (`bottom_y - proj_y`).
    pub seat_single_foot_canvas: (f32, f32),
    /// Slot 0 canvas-space foot-plane anchor (double left bed or CatTree 2F dish).
    pub seat_slot0_foot_canvas: (f32, f32),
    /// Slot 1 canvas-space foot-plane anchor (double right bed or CatTree 1F cave).
    pub seat_slot1_foot_canvas: (f32, f32),
}

impl BakedBedMetrics {
    #[inline]
    pub const fn seat_foot_canvas(&self, is_double: bool, slot_index: usize) -> (f32, f32) {
        if !is_double {
            self.seat_single_foot_canvas
        } else if slot_index == 1 {
            self.seat_slot1_foot_canvas
        } else {
            self.seat_slot0_foot_canvas
        }
    }
}

/// Screen-space work-area rectangle (excludes taskbar).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WorkAreaRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl WorkAreaRect {
    #[inline]
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    #[inline]
    pub const fn width(self) -> i32 {
        self.right - self.left
    }

    #[inline]
    pub const fn height(self) -> i32 {
        self.bottom - self.top
    }

    #[inline]
    pub const fn is_empty(self) -> bool {
        self.right <= self.left || self.bottom <= self.top
    }

    #[inline]
    pub fn primary() -> Self {
        primary_work_area()
    }
}

/// Snapshot fed to the right-click「桌面快捷玩具盒」native Win32 menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatBedMenuState {
    pub is_chinese: bool,
    pub fish_treats: u32,
    pub treat_active: bool,
    pub laser_active: bool,
    pub yarn_active: bool,
    pub fish_tug_active: bool,
    pub screen_glass_playing: bool,
    pub spider_active: bool,
    pub sunbeam_active: bool,
    pub focus_active: bool,
    pub skin: CatBedSkin,
    /// Unlock flags indexed by `[CloudCushion, WoodTent, FruitJelly, CatTree]`.
    pub unlocked_skins: [bool; 4],
    pub layout: CatBedLayout,
    pub occupied_count: u8,
    pub paused: bool,
    pub hidden_for_fullscreen: bool,
}

impl Default for CatBedMenuState {
    fn default() -> Self {
        Self {
            is_chinese: true,
            fish_treats: 0,
            treat_active: false,
            laser_active: false,
            yarn_active: false,
            fish_tug_active: false,
            screen_glass_playing: false,
            spider_active: false,
            sunbeam_active: false,
            focus_active: false,
            skin: CatBedSkin::CloudCushion,
            unlocked_skins: [true, false, false, false],
            layout: CatBedLayout::Auto,
            occupied_count: 0,
            paused: false,
            hidden_for_fullscreen: false,
        }
    }
}

impl CatBedMenuState {
    #[inline]
    pub const fn skin_index(skin: CatBedSkin) -> usize {
        match skin {
            CatBedSkin::CloudCushion => 0,
            CatBedSkin::WoodTent => 1,
            CatBedSkin::FruitJelly => 2,
            CatBedSkin::CatTree => 3,
        }
    }

    #[inline]
    pub const fn is_skin_unlocked(&self, skin: CatBedSkin) -> bool {
        if skin.price() == 0 {
            return true;
        }
        self.unlocked_skins[Self::skin_index(skin)]
    }
}

/// Interaction & toybox menu events emitted by [`CatBedWindow`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CatBedEvent {
    Dragged { x_ratio: f32 },
    DragFinished { x_ratio: f32 },
    Poked { click_x: i32, click_y: i32 },
    DoubleClicked,
    ToggleTreatStick,
    ToggleLaserPointer,
    ToggleYarnBall,
    ToggleFishTug,
    ToggleScreenGlass,
    TriggerSpiderRighting,
    ToggleSunbeam,
    ToggleFocusQuick,
    SelectSkin(CatBedSkin),
    SelectLayout(CatBedLayout),
    WakeAllCats,
    OpenSettings,
    HideBed,
}

// =============================================================================
// Win32 constants, structs & FFI declarations (zero external deps)
// =============================================================================

const WS_POPUP: u32 = 0x8000_0000;
const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
const WS_EX_TOPMOST: u32 = 0x0000_0008;
const WS_EX_LAYERED: u32 = 0x0008_0000;
const WS_EX_NOACTIVATE: u32 = 0x0800_0000;

const CS_DBLCLKS: u32 = 0x0008;

const GWL_EXSTYLE: i32 = -20;

const SW_HIDE: i32 = 0;
const SW_SHOWNOACTIVATE: i32 = 4;

const HWND_TOPMOST: isize = -1;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;

const WM_NULL: u32 = 0x0000;
const WM_DESTROY: u32 = 0x0002;
const WM_MOUSEACTIVATE: u32 = 0x0021;
const WM_NCHITTEST: u32 = 0x0084;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_LBUTTONDBLCLK: u32 = 0x0203;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_CAPTURECHANGED: u32 = 0x0215;

const MA_NOACTIVATE: isize = 3;
const HTTRANSPARENT: isize = -1;

const AC_SRC_OVER: u8 = 0x00;
const AC_SRC_ALPHA: u8 = 0x01;
const ULW_ALPHA: u32 = 0x0000_0002;
const BI_RGB: u32 = 0;
const DIB_RGB_COLORS: u32 = 0;

const IDC_ARROW: usize = 32512;
const SPI_GETWORKAREA: u32 = 0x0030;

const MF_STRING: u32 = 0x0000_0000;
const MF_GRAYED: u32 = 0x0000_0001;
const MF_CHECKED: u32 = 0x0000_0008;
const MF_POPUP: u32 = 0x0000_0010;
const MF_SEPARATOR: u32 = 0x0000_0800;
const MF_UNCHECKED: u32 = 0x0000_0000;

const TPM_LEFTALIGN: u32 = 0x0000;
const TPM_BOTTOMALIGN: u32 = 0x0020;
const TPM_RIGHTBUTTON: u32 = 0x0002;
const TPM_NONOTIFY: u32 = 0x0080;
const TPM_RETURNCMD: u32 = 0x0100;

// Toybox popup command IDs
const CMD_TREAT_STICK: usize = 101;
const CMD_LASER_POINTER: usize = 102;
const CMD_YARN_BALL: usize = 103;
const CMD_FISH_TUG: usize = 104;
const CMD_SCREEN_GLASS: usize = 105;
const CMD_SPIDER_CLIMB: usize = 106;
const CMD_WAKE_CATS: usize = 107;
const CMD_OPEN_SETTINGS: usize = 108;
const CMD_HIDE_BED: usize = 109;
const CMD_TOGGLE_SUNBEAM: usize = 110;
const CMD_TOGGLE_FOCUS_QUICK: usize = 111;

const CMD_SKIN_BASE: usize = 200;
const CMD_LAYOUT_BASE: usize = 300;

const BACK_CLASS_NAME: &str = "CatCursorV2CatBedBack";
const FRONT_CLASS_NAME: &str = "CatCursorV2CatBedFront";

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct WinPoint {
    x: i32,
    y: i32,
}

#[allow(dead_code)]
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct WinSize {
    cx: i32,
    cy: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct WinRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[allow(dead_code)]
#[repr(C)]
#[derive(Clone, Copy)]
struct BlendFunction {
    blend_op: u8,
    blend_flags: u8,
    source_constant_alpha: u8,
    alpha_format: u8,
}

#[allow(dead_code)]
#[repr(C)]
#[derive(Clone, Copy, Default)]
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

#[allow(dead_code)]
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct RgbQuad {
    rgb_blue: u8,
    rgb_green: u8,
    rgb_red: u8,
    rgb_reserved: u8,
}

#[allow(dead_code)]
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct BitmapInfo {
    bmi_header: BitmapInfoHeader,
    bmi_colors: [RgbQuad; 1],
}

#[allow(dead_code)]
#[repr(C)]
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
    fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
    fn SetWindowLongPtrW(hwnd: isize, index: i32, new_long: isize) -> isize;
    fn GetDC(hwnd: isize) -> isize;
    fn ReleaseDC(hwnd: isize, hdc: isize) -> i32;
    fn GetCursorPos(lp_point: *mut WinPoint) -> i32;
    fn GetCapture() -> isize;
    fn SetCapture(hwnd: isize) -> isize;
    fn ReleaseCapture() -> i32;
    fn LoadCursorW(instance: isize, name: *const u16) -> isize;
    fn PostMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> i32;
    fn SystemParametersInfoW(
        ui_action: u32,
        ui_param: u32,
        pv_param: *mut c_void,
        f_win_ini: u32,
    ) -> i32;
    fn UpdateLayeredWindow(
        hwnd: isize,
        hdc_dst: isize,
        ppt_dst: *const WinPoint,
        psize: *const WinSize,
        hdc_src: isize,
        ppt_src: *const WinPoint,
        cr_key: u32,
        pblend: *const BlendFunction,
        dw_flags: u32,
    ) -> i32;
    fn CreatePopupMenu() -> isize;
    fn DestroyMenu(hmenu: isize) -> i32;
    fn AppendMenuW(hmenu: isize, flags: u32, id_new_item: usize, new_item: *const u16) -> i32;
    fn CheckMenuItem(hmenu: isize, id_check_item: u32, check: u32) -> u32;
    fn TrackPopupMenu(
        hmenu: isize,
        flags: u32,
        x: i32,
        y: i32,
        reserved: i32,
        hwnd: isize,
        prc_rect: *const WinRect,
    ) -> i32;
}

// =============================================================================
// Thread-local message router state (never borrow across modal Win32 calls!)
// =============================================================================

struct BedWindowState {
    visible: bool,
    click_through: bool,
    x_ratio: f32,
    work_area: WorkAreaRect,
    mouse_down: bool,
    is_dragging: bool,
    releasing_capture: bool,
    ignore_next_lbuttonup: bool,
    drag_start_x: i32,
    drag_start_y: i32,
    drag_start_ratio: f32,
    drag_work_area: WorkAreaRect,
    last_click_at: Option<Instant>,
    menu_state: CatBedMenuState,
    pending_events: Vec<CatBedEvent>,
}

impl Default for BedWindowState {
    fn default() -> Self {
        Self {
            visible: false,
            click_through: false,
            x_ratio: 0.80,
            work_area: WorkAreaRect::default(),
            mouse_down: false,
            is_dragging: false,
            releasing_capture: false,
            ignore_next_lbuttonup: false,
            drag_start_x: 0,
            drag_start_y: 0,
            drag_start_ratio: 0.80,
            drag_work_area: WorkAreaRect::default(),
            last_click_at: None,
            menu_state: CatBedMenuState::default(),
            pending_events: Vec::new(),
        }
    }
}

thread_local! {
    static BED_STATE: RefCell<HashMap<isize, BedWindowState>> = RefCell::new(HashMap::new());
}

// =============================================================================
// 32bpp premultiplied BGRA DIB surface (RAII zero-leak)
// =============================================================================

struct LayeredDibSurface {
    screen_dc: isize,
    mem_dc: isize,
    h_dib: isize,
    h_old_obj: isize,
    dib_bits: *mut u8,
    width: u32,
    height: u32,
}

impl LayeredDibSurface {
    fn create(width: u32, height: u32) -> Result<Self, String> {
        let w = width.max(1);
        let h = height.max(1);

        let screen_dc = unsafe { GetDC(0) };
        if screen_dc == 0 {
            return Err("GetDC(0) failed for CatBedWindow DIB".to_owned());
        }

        let mem_dc = unsafe { CreateCompatibleDC(screen_dc) };
        if mem_dc == 0 {
            unsafe {
                let _ = ReleaseDC(0, screen_dc);
            }
            return Err("CreateCompatibleDC failed for CatBedWindow DIB".to_owned());
        }

        let bmi = BitmapInfo {
            bmi_header: BitmapInfoHeader {
                bi_size: size_of::<BitmapInfoHeader>() as u32,
                bi_width: w as i32,
                // Negative height -> top-down DIB (row 0 = top), matching baked RGBA buffers.
                bi_height: -(h as i32),
                bi_planes: 1,
                bi_bit_count: 32,
                bi_compression: BI_RGB,
                ..BitmapInfoHeader::default()
            },
            bmi_colors: [RgbQuad::default(); 1],
        };

        let mut bits: *mut c_void = core::ptr::null_mut();
        let h_dib = unsafe {
            CreateDIBSection(
                mem_dc,
                &bmi,
                DIB_RGB_COLORS,
                &mut bits,
                0,
                0,
            )
        };
        if h_dib == 0 || bits.is_null() {
            if h_dib != 0 {
                unsafe {
                    let _ = DeleteObject(h_dib);
                }
            }
            unsafe {
                let _ = DeleteDC(mem_dc);
                let _ = ReleaseDC(0, screen_dc);
            }
            return Err("CreateDIBSection failed for CatBedWindow DIB".to_owned());
        }

        let h_old_obj = unsafe { SelectObject(mem_dc, h_dib) };

        Ok(Self {
            screen_dc,
            mem_dc,
            h_dib,
            h_old_obj,
            dib_bits: bits.cast::<u8>(),
            width: w,
            height: h,
        })
    }

    #[inline]
    fn pixel_bytes_mut(&mut self) -> Option<&mut [u8]> {
        if self.dib_bits.is_null() {
            return None;
        }
        let len = (self.width as usize)
            .checked_mul(self.height as usize)?
            .checked_mul(4)?;
        Some(unsafe { core::slice::from_raw_parts_mut(self.dib_bits, len) })
    }

    fn present(&self, hwnd: isize, win_x: i32, win_y: i32) {
        if hwnd == 0 || self.mem_dc == 0 || self.screen_dc == 0 {
            return;
        }
        let dst_pt = WinPoint { x: win_x, y: win_y };
        let src_pt = WinPoint { x: 0, y: 0 };
        let size = WinSize {
            cx: self.width as i32,
            cy: self.height as i32,
        };
        let blend = BlendFunction {
            blend_op: AC_SRC_OVER,
            blend_flags: 0,
            source_constant_alpha: 255,
            alpha_format: AC_SRC_ALPHA,
        };
        unsafe {
            let _ = GdiFlush();
            let _ = UpdateLayeredWindow(
                hwnd,
                self.screen_dc,
                &dst_pt,
                &size,
                self.mem_dc,
                &src_pt,
                0,
                &blend,
                ULW_ALPHA,
            );
        }
    }

    fn release(&mut self) {
        if self.mem_dc != 0 {
            if self.h_old_obj != 0 {
                unsafe {
                    let _ = SelectObject(self.mem_dc, self.h_old_obj);
                }
                self.h_old_obj = 0;
            }
            if self.h_dib != 0 {
                unsafe {
                    let _ = DeleteObject(self.h_dib);
                }
                self.h_dib = 0;
            }
            unsafe {
                let _ = DeleteDC(self.mem_dc);
            }
            self.mem_dc = 0;
        } else if self.h_dib != 0 {
            unsafe {
                let _ = DeleteObject(self.h_dib);
            }
            self.h_dib = 0;
        }
        if self.screen_dc != 0 {
            unsafe {
                let _ = ReleaseDC(0, self.screen_dc);
            }
            self.screen_dc = 0;
        }
        self.dib_bits = core::ptr::null_mut();
    }
}

impl Drop for LayeredDibSurface {
    fn drop(&mut self) {
        self.release();
    }
}

// =============================================================================
// Public CatBedWindow controller
// =============================================================================

/// Dual-layer 3D SDF Cat Bed window with sandwich Z-ordering, taskbar dragging,
/// poke paw-swipe/wobble, magnetic drop halo, night-lamp, and v1 quick toybox menu.
pub struct CatBedWindow {
    back_hwnd: isize,
    front_hwnd: isize,
    back_surface: LayeredDibSurface,
    front_surface: LayeredDibSurface,

    // Decoupled premultiplied RGBA8 layers received from `cat-render::cat_bed_baker`.
    baked_w: u32,
    baked_h: u32,
    baked_metrics: Option<BakedBedMetrics>,
    back_rgba: Vec<u8>,
    front_rgba: Vec<u8>,

    canvas_w: u32,
    canvas_h: u32,
    scale: f32,
    x_ratio: f32,
    skin: CatBedSkin,
    is_double: bool,
    occupied_count: u8,

    visible: bool,
    click_through: bool,
    dirty: bool,
    last_win_x: i32,
    last_win_y: i32,
    last_drawn_scale: f32,
    last_drawn_skin: Option<CatBedSkin>,
    last_drawn_double: bool,

    // Cozy night-lamp state (~12 FPS when glowing; 0 redraws during daytime)
    night_warmth: f32,
    last_drawn_night_warmth: f32,
    last_drawn_night_on: bool,
    night_time_sec: f32,
    night_redraw_accum: f32,

    // Magnetic drop glow & plush sink states
    magnet_target: f32,
    magnet_highlight: f32,
    sink_amount: f32,

    // Wobble (~0.45s), cozy squeeze bulge (~0.72s), and pink paw-swipe (~0.28s)
    wobble_timer: f32,
    wobble_dur: f32,
    wobble_amp: f32,
    bulge_timer: f32,
    bulge_dur: f32,
    paw_timer: f32,
    paw_dur: f32,
    paw_dir_x: f32,
    paw_dir_y: f32,
    paw_side: f32,
    paw_dark_tabby: bool,
    paw_upper_perch: bool,
}

impl CatBedWindow {
    /// Creates both the interactive back window and the permanently click-through front window.
    /// Windows start hidden until [`CatBedWindow::advance_and_sync`] is called with `show = true`.
    pub fn create(
        skin: CatBedSkin,
        is_double: bool,
        x_ratio: f32,
        scale: f32,
    ) -> Result<Self, String> {
        let clamped_scale = clamp_scale(scale);
        let clamped_ratio = clamp_x_ratio(x_ratio);
        let (canvas_w, canvas_h) = Self::compute_canvas_size(skin, is_double, clamped_scale);

        let hinstance = unsafe { GetModuleHandleW(core::ptr::null()) };
        if hinstance == 0 {
            return Err("GetModuleHandleW(NULL) failed".to_owned());
        }

        register_window_class(hinstance, BACK_CLASS_NAME, CS_DBLCLKS, back_wnd_proc);
        register_window_class(hinstance, FRONT_CLASS_NAME, 0, front_wnd_proc);

        let back_ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let front_ex = back_ex | WS_EX_TRANSPARENT;

        let back_cls = wide_z(BACK_CLASS_NAME);
        let back_title = wide_z("DeskMew CatBed Back");
        let back_hwnd = unsafe {
            CreateWindowExW(
                back_ex,
                back_cls.as_ptr(),
                back_title.as_ptr(),
                WS_POPUP,
                0,
                0,
                canvas_w as i32,
                canvas_h as i32,
                0,
                0,
                hinstance,
                core::ptr::null_mut(),
            )
        };
        if back_hwnd == 0 {
            return Err("CreateWindowExW failed for CatBed back window".to_owned());
        }

        let front_cls = wide_z(FRONT_CLASS_NAME);
        let front_title = wide_z("DeskMew CatBed Front");
        let front_hwnd = unsafe {
            CreateWindowExW(
                front_ex,
                front_cls.as_ptr(),
                front_title.as_ptr(),
                WS_POPUP,
                0,
                0,
                canvas_w as i32,
                canvas_h as i32,
                0,
                0,
                hinstance,
                core::ptr::null_mut(),
            )
        };
        if front_hwnd == 0 {
            unsafe {
                let _ = DestroyWindow(back_hwnd);
            }
            return Err("CreateWindowExW failed for CatBed front window".to_owned());
        }

        let back_surface = match LayeredDibSurface::create(canvas_w, canvas_h) {
            Ok(s) => s,
            Err(err) => {
                unsafe {
                    let _ = DestroyWindow(front_hwnd);
                    let _ = DestroyWindow(back_hwnd);
                }
                return Err(err);
            }
        };

        let front_surface = match LayeredDibSurface::create(canvas_w, canvas_h) {
            Ok(s) => s,
            Err(err) => {
                drop(back_surface);
                unsafe {
                    let _ = DestroyWindow(front_hwnd);
                    let _ = DestroyWindow(back_hwnd);
                }
                return Err(err);
            }
        };

        BED_STATE.with(|s| {
            s.borrow_mut().insert(
                back_hwnd,
                BedWindowState {
                    visible: false,
                    click_through: false,
                    x_ratio: clamped_ratio,
                    work_area: WorkAreaRect::primary(),
                    menu_state: CatBedMenuState {
                        skin,
                        ..CatBedMenuState::default()
                    },
                    ..BedWindowState::default()
                },
            );
        });

        Ok(Self {
            back_hwnd,
            front_hwnd,
            back_surface,
            front_surface,
            baked_w: 0,
            baked_h: 0,
            baked_metrics: None,
            back_rgba: Vec::new(),
            front_rgba: Vec::new(),
            canvas_w,
            canvas_h,
            scale: clamped_scale,
            x_ratio: clamped_ratio,
            skin,
            is_double,
            occupied_count: 0,
            visible: false,
            click_through: false,
            dirty: true,
            last_win_x: i32::MIN,
            last_win_y: i32::MIN,
            last_drawn_scale: -1.0,
            last_drawn_skin: None,
            last_drawn_double: false,
            night_warmth: 0.0,
            last_drawn_night_warmth: -1.0,
            last_drawn_night_on: false,
            night_time_sec: 0.0,
            night_redraw_accum: 0.0,
            magnet_target: 0.0,
            magnet_highlight: 0.0,
            sink_amount: 0.0,
            wobble_timer: 0.0,
            wobble_dur: DEFAULT_WOBBLE_DURATION,
            wobble_amp: 0.0,
            bulge_timer: 0.0,
            bulge_dur: DEFAULT_BULGE_DURATION,
            paw_timer: 0.0,
            paw_dur: PAW_SWIPE_DURATION,
            paw_dir_x: 0.0,
            paw_dir_y: -1.0,
            paw_side: 0.0,
            paw_dark_tabby: false,
            paw_upper_perch: false,
        })
    }

    #[inline]
    pub fn back_hwnd(&self) -> isize {
        self.back_hwnd
    }

    #[inline]
    pub fn front_hwnd(&self) -> isize {
        self.front_hwnd
    }

    #[inline]
    pub fn x_ratio(&self) -> f32 {
        self.x_ratio
    }

    pub fn set_x_ratio(&mut self, ratio: f32) {
        let clamped = clamp_x_ratio(ratio);
        self.x_ratio = clamped;
        let key = self.back_hwnd;
        BED_STATE.with(|s| {
            if let Some(st) = s.borrow_mut().get_mut(&key) {
                st.x_ratio = clamped;
            }
        });
    }

    #[inline]
    pub fn scale(&self) -> f32 {
        self.scale
    }

    #[inline]
    pub fn skin(&self) -> CatBedSkin {
        self.skin
    }

    #[inline]
    pub fn is_double(&self) -> bool {
        self.is_double
    }

    #[inline]
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    #[inline]
    pub fn is_click_through(&self) -> bool {
        self.click_through
    }

    pub fn is_dragging(&self) -> bool {
        let key = self.back_hwnd;
        BED_STATE.with(|s| {
            s.borrow()
                .get(&key)
                .map(|st| st.is_dragging)
                .unwrap_or(false)
        })
    }

    #[inline]
    pub fn is_animating(&self) -> bool {
        self.wobble_timer > 0.0
            || self.bulge_timer > 0.0
            || self.paw_timer > 0.0
            || (self.magnet_highlight - self.magnet_target).abs() > MAGNET_EPS
            || (self.sink_amount - self.sink_target()).abs() > SINK_EPS
    }

    #[inline]
    pub fn canvas_size(&self) -> (u32, u32) {
        (self.canvas_w, self.canvas_h)
    }

    #[inline]
    pub fn magnet_highlight(&self) -> f32 {
        self.magnet_highlight
    }

    /// Uploads premultiplied RGBA8 baked layers produced by `cat-render::cat_bed_baker`.
    /// Passing an empty `front_rgba` is allowed (front rim will render empty until supplied).
    pub fn set_baked_layers(
        &mut self,
        width: u32,
        height: u32,
        back_rgba: &[u8],
        front_rgba: &[u8],
    ) {
        if width == 0 || height == 0 {
            return;
        }
        let Some(expected) = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
        else {
            return;
        };
        if back_rgba.len() != expected {
            return;
        }
        if !front_rgba.is_empty() && front_rgba.len() != expected {
            return;
        }

        self.baked_w = width;
        self.baked_h = height;
        self.baked_metrics = None;
        self.back_rgba.clear();
        self.back_rgba.extend_from_slice(back_rgba);
        self.front_rgba.clear();
        if !front_rgba.is_empty() {
            self.front_rgba.extend_from_slice(front_rgba);
        }
        self.dirty = true;
    }

    /// Uploads premultiplied RGBA8 baked layers together with their exact quantized
    /// `BakedBedMetrics` so cat seat anchors align pixel-exact with the baked pixels.
    pub fn set_baked_layers_with_metrics(
        &mut self,
        width: u32,
        height: u32,
        back_rgba: &[u8],
        front_rgba: &[u8],
        metrics: BakedBedMetrics,
    ) {
        self.set_baked_layers(width, height, back_rgba, front_rgba);
        if self.baked_w == width
            && self.baked_h == height
            && metrics.width == width
            && metrics.height == height
        {
            self.baked_metrics = Some(metrics);
        }
    }

    /// Updates skin / room layout and resizes DIB surfaces when canonical dimensions change.
    pub fn set_appearance(&mut self, skin: CatBedSkin, is_double: bool) {
        if self.skin == skin && self.is_double == is_double {
            return;
        }
        self.skin = skin;
        self.is_double = is_double;
        self.baked_metrics = None;
        self.dirty = true;
        let (target_w, target_h) = Self::compute_canvas_size(skin, is_double, self.scale);
        if target_w != self.canvas_w || target_h != self.canvas_h {
            let _ = self.resize_surfaces(target_w, target_h);
        }
    }

    /// Synchronizes the snapshot used by the right-click「桌面快捷玩具盒」menu.
    pub fn set_menu_state(&mut self, state: CatBedMenuState) {
        let key = self.back_hwnd;
        BED_STATE.with(|s| {
            if let Some(st) = s.borrow_mut().get_mut(&key) {
                st.menu_state = state;
            }
        });
    }

    /// Updates occupied cat count (`0..=2`) to drive subtle plush sink compression.
    pub fn set_occupied_count(&mut self, count: u8) {
        let clamped = count.min(2);
        if self.occupied_count != clamped {
            self.occupied_count = clamped;
            self.dirty = true;
        }
    }

    /// Activates or clears the warm amber magnetic drop halo + 5% hover amplification.
    pub fn set_magnet_highlight(&mut self, active: bool) {
        let next = if active { 1.0 } else { 0.0 };
        if (self.magnet_target - next).abs() > 0.001 {
            self.magnet_target = next;
        }
    }

    /// Toggles click-through on the **back** window only.
    /// `front_hwnd` remains permanently `WS_EX_TRANSPARENT`.
    pub fn set_click_through(&mut self, pass_through: bool) {
        if self.click_through == pass_through {
            return;
        }
        self.click_through = pass_through;
        let key = self.back_hwnd;
        if pass_through {
            // Update click_through + cancel active drag/press in one borrow, then exit
            // borrow before calling ReleaseCapture() to guarantee zero re-entrancy.
            BED_STATE.with(|s| {
                if let Some(st) = s.borrow_mut().get_mut(&key) {
                    st.click_through = true;
                }
            });
            self.cancel_interaction_and_capture();
        } else {
            BED_STATE.with(|s| {
                if let Some(st) = s.borrow_mut().get_mut(&key) {
                    st.click_through = false;
                }
            });
        }
        apply_back_transparent_style(self.back_hwnd, pass_through || !self.visible);
    }

    /// Hides both windows, forces `WS_EX_TRANSPARENT` on `back_hwnd`, and clears drag/capture state.
    pub fn hide(&mut self) {
        self.cancel_interaction_and_capture();
        self.magnet_target = 0.0;
        self.magnet_highlight = 0.0;
        self.visible = false;
        self.last_win_x = i32::MIN;
        self.last_win_y = i32::MIN;

        let key = self.back_hwnd;
        BED_STATE.with(|s| {
            if let Some(st) = s.borrow_mut().get_mut(&key) {
                st.visible = false;
            }
        });

        apply_back_transparent_style(self.back_hwnd, true);
        unsafe {
            let _ = ShowWindow(self.back_hwnd, SW_HIDE);
            let _ = ShowWindow(self.front_hwnd, SW_HIDE);
        }
    }

    /// Triggers a damped horizontal spring wobble (~0.45s default).
    pub fn trigger_wobble(&mut self, strength: f32, duration: f32) {
        self.wobble_dur = duration.max(0.18);
        self.wobble_timer = self.wobble_dur;
        self.wobble_amp = strength.clamp(0.2, 2.0);
        self.dirty = true;
    }

    /// Triggers a cozy plush squeeze/bulge (~0.72s default) with gentle wobble.
    pub fn trigger_bulge(&mut self, duration: f32) {
        self.bulge_dur = duration.max(0.28);
        self.bulge_timer = self.bulge_dur;
        self.wobble_dur = self.bulge_dur;
        self.wobble_timer = self.bulge_dur;
        self.wobble_amp = 0.75;
        self.dirty = true;
    }

    /// Triggers the 0.28s lightning pink paw-swipe emerging from the bed rim/cave toward the cursor.
    pub fn trigger_paw_swipe(
        &mut self,
        toward_mouse_x: f32,
        toward_mouse_y: f32,
        work_area: WorkAreaRect,
        dark_tabby: bool,
        upper_perch: bool,
    ) {
        let (cx, bottom_y) = Self::compute_box_geometry(work_area, self.x_ratio, self.scale);
        let use_upper = self.skin == CatBedSkin::CatTree && (!self.is_double || upper_perch);
        let s_baked = self.effective_baked_scale() * 0.95;
        let origin_x = if self.skin == CatBedSkin::CatTree && self.is_double {
            if use_upper {
                cx + 28.0 * s_baked
            } else {
                cx - 28.0 * s_baked
            }
        } else {
            cx
        };
        let rim_offset = if use_upper {
            92.0
        } else if self.skin == CatBedSkin::CatTree {
            46.0
        } else {
            32.0
        };
        let rim_y = bottom_y - rim_offset * s_baked;
        let (dir_x, dir_y, side) = compute_paw_direction(toward_mouse_x - origin_x, toward_mouse_y - rim_y);
        self.paw_dir_x = dir_x;
        self.paw_dir_y = dir_y;
        self.paw_side = side;
        self.paw_dur = PAW_SWIPE_DURATION;
        self.paw_timer = PAW_SWIPE_DURATION;
        self.paw_dark_tabby = dark_tabby;
        self.paw_upper_perch = use_upper;
        self.dirty = true;
    }

    /// Advances active animations and updates layered windows only when needed.
    ///
    /// Returns `true` if `UpdateLayeredWindow` was invoked this tick, `false` when idle
    /// (strictly 0 redraws during daytime stationary state).
    pub fn advance_and_sync(
        &mut self,
        dt: f32,
        work_area: WorkAreaRect,
        x_ratio: f32,
        scale: f32,
        show: bool,
        night_warmth: f32,
    ) -> bool {
        if !show {
            if self.visible {
                self.hide();
            }
            return false;
        }

        let wa = resolve_work_area(work_area);
        let dt = if dt.is_finite() {
            dt.clamp(0.0, 0.1)
        } else {
            0.0
        };

        self.night_warmth = clamp01(night_warmth);
        let lamp_active = self.night_warmth > 0.05 && self.skin != CatBedSkin::WoodTent;
        let night_on = lamp_active && self.night_warmth > NIGHT_THRESHOLD;
        let mut night_dirty = false;
        if lamp_active {
            self.night_time_sec += dt;
            self.night_redraw_accum += dt;
            if self.night_redraw_accum >= NIGHT_FRAME_INTERVAL
                || (self.night_warmth - self.last_drawn_night_warmth).abs() > 0.02
                || night_on != self.last_drawn_night_on
            {
                night_dirty = true;
                self.night_redraw_accum = 0.0;
            }
        } else if self.last_drawn_night_warmth > 0.01 || night_on != self.last_drawn_night_on {
            night_dirty = true;
            self.night_redraw_accum = 0.0;
        }

        let mut anim_dirty = false;
        if self.wobble_timer > 0.0 {
            self.wobble_timer = (self.wobble_timer - dt).max(0.0);
            anim_dirty = true;
        }
        if self.bulge_timer > 0.0 {
            self.bulge_timer = (self.bulge_timer - dt).max(0.0);
            anim_dirty = true;
        }
        if self.paw_timer > 0.0 {
            self.paw_timer = (self.paw_timer - dt).max(0.0);
            anim_dirty = true;
        }

        let mag_diff = self.magnet_target - self.magnet_highlight;
        if mag_diff.abs() > MAGNET_EPS {
            let step = (dt * 10.5).min(1.0);
            self.magnet_highlight = clamp01(self.magnet_highlight + mag_diff * step);
            if (self.magnet_target - self.magnet_highlight).abs() <= MAGNET_EPS {
                self.magnet_highlight = self.magnet_target;
            }
            anim_dirty = true;
        }

        let sink_target = self.sink_target();
        let sink_diff = sink_target - self.sink_amount;
        if sink_diff.abs() > SINK_EPS {
            let step = (dt * 9.0).min(1.0);
            self.sink_amount = clamp01(self.sink_amount + sink_diff * step);
            if (sink_target - self.sink_amount).abs() <= SINK_EPS {
                self.sink_amount = sink_target;
            }
            anim_dirty = true;
        }

        let next_scale = clamp_scale(scale);
        let (target_w, target_h) = Self::compute_canvas_size(self.skin, self.is_double, next_scale);
        let size_changed = target_w != self.canvas_w || target_h != self.canvas_h;
        if (next_scale - self.scale).abs() > 0.005 || size_changed {
            if !size_changed || self.resize_surfaces(target_w, target_h) {
                self.scale = next_scale;
                self.dirty = true;
            }
        }

        self.x_ratio = clamp_x_ratio(x_ratio);
        let key = self.back_hwnd;
        BED_STATE.with(|s| {
            if let Some(st) = s.borrow_mut().get_mut(&key) {
                st.x_ratio = self.x_ratio;
                st.work_area = wa;
            }
        });

        let (win_x, win_y) =
            Self::compute_window_origin(wa, self.x_ratio, self.scale, self.canvas_w, self.canvas_h);

        let look_changed = self.last_drawn_skin != Some(self.skin)
            || self.last_drawn_double != self.is_double
            || (self.last_drawn_scale - self.scale).abs() > 0.005;
        let becoming_visible = !self.visible;
        let need_redraw = self.dirty || anim_dirty || night_dirty || look_changed || becoming_visible;
        let need_move = win_x != self.last_win_x || win_y != self.last_win_y;

        // Strictly zero redraws & zero Win32 calls when stationary in daytime!
        if !need_redraw && !need_move {
            return false;
        }

        if becoming_visible {
            self.visible = true;
            BED_STATE.with(|s| {
                if let Some(st) = s.borrow_mut().get_mut(&key) {
                    st.visible = true;
                }
            });
            apply_back_transparent_style(self.back_hwnd, self.click_through);
            unsafe {
                let _ = ShowWindow(self.back_hwnd, SW_SHOWNOACTIVATE);
                let _ = ShowWindow(self.front_hwnd, SW_SHOWNOACTIVATE);
            }
        }

        let mut presented = false;
        if need_redraw {
            let (wobble_x, bulge_x, bulge_y, paw_extend) = self.evaluate_anim_offsets();
            let mag_scale = 1.0 + 0.05 * self.magnet_highlight;
            let sink_squash_y = 1.0 - self.sink_amount * 0.032;
            let sink_spread_x = 1.0 + self.sink_amount * 0.018;
            let eff_sx = (1.0 + bulge_x) * mag_scale * sink_spread_x;
            let eff_sy = (1.0 + bulge_y) * mag_scale * sink_squash_y;

            self.render_back_surface(wobble_x, eff_sx, eff_sy);
            self.render_front_surface(wobble_x, eff_sx, eff_sy, paw_extend);

            self.back_surface.present(self.back_hwnd, win_x, win_y);
            self.front_surface.present(self.front_hwnd, win_x, win_y);

            self.last_drawn_scale = self.scale;
            self.last_drawn_skin = Some(self.skin);
            self.last_drawn_double = self.is_double;
            self.last_drawn_night_warmth = if lamp_active { self.night_warmth } else { 0.0 };
            self.last_drawn_night_on = night_on;
            self.dirty = false;
            presented = true;
        } else if need_move {
            move_window_only(self.back_hwnd, win_x, win_y);
            move_window_only(self.front_hwnd, win_x, win_y);
        }

        self.last_win_x = win_x;
        self.last_win_y = win_y;
        presented
    }

    /// Synchronizes sandwich Z-order:
    /// `back_hwnd` → `cat_hwnds` → `front_hwnd` → `top_overlay_hwnds`.
    ///
    /// Even when the cat bed is hidden, `top_overlay_hwnds` (active toys such as treat stick,
    /// laser dot, yarn ball, or golden fish) are unconditionally kept topmost!
    pub fn sync_z_order(&self, cat_hwnds: &[isize], top_overlay_hwnds: &[isize]) {
        self.sync_z_order_detailed(cat_hwnds, &[], top_overlay_hwnds);
    }

    /// Extended sandwich Z-order supporting CatTree 2F lookout cats / free-roaming cats
    /// above `front_hwnd`:
    /// `back_hwnd` → `behind_front_cats` → `front_hwnd` → `above_front_cats` → `top_overlay_hwnds`.
    pub fn sync_z_order_detailed(
        &self,
        behind_front_cats: &[isize],
        above_front_cats: &[isize],
        top_overlay_hwnds: &[isize],
    ) {
        let plan = build_z_order_plan(
            self.visible,
            self.back_hwnd,
            self.front_hwnd,
            behind_front_cats,
            above_front_cats,
            top_overlay_hwnds,
        );
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        for hwnd in plan {
            unsafe {
                let _ = SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, flags);
            }
        }
    }

    /// Drains all interaction and quick-menu events queued since the previous frame.
    pub fn drain_events(&mut self) -> Vec<CatBedEvent> {
        let key = self.back_hwnd;
        BED_STATE.with(|s| {
            if let Some(st) = s.borrow_mut().get_mut(&key) {
                core::mem::take(&mut st.pending_events)
            } else {
                Vec::new()
            }
        })
    }

    /// Returns screen-space cat seat anchor `(seat_x, seat_y)` (includes v1 `-32 * scale` foot offset),
    /// directly reusing stored `BakedBedMetrics` when available so seats align 100% with the quantized bake.
    pub fn get_slot_seat(&self, slot_index: usize, work_area: WorkAreaRect) -> (f32, f32) {
        if let Some(m) = self.active_baked_metrics() {
            return Self::slot_seat_from_metrics(
                &m,
                self.is_double,
                slot_index,
                work_area,
                self.x_ratio,
                self.scale,
            );
        }
        Self::slot_seat_for(slot_index, work_area, self.x_ratio, self.scale, self.skin, self.is_double)
    }

    /// Picks the best unoccupied slot index for a dropped cat (1:1 port of `CatBoxForm.PickDropSlot`).
    pub fn pick_drop_slot(
        &self,
        drop_x: f32,
        drop_y: f32,
        work_area: WorkAreaRect,
        occupied_mask: u8,
    ) -> Option<usize> {
        if !self.is_double {
            return if (occupied_mask & 1) == 0 {
                Some(0)
            } else {
                None
            };
        }
        let free0 = (occupied_mask & 1) == 0;
        let free1 = (occupied_mask & 2) == 0;
        match (free0, free1) {
            (false, false) => None,
            (true, false) => Some(0),
            (false, true) => Some(1),
            (true, true) => {
                let (x0, y0) = self.get_slot_seat(0, work_area);
                let (x1, y1) = self.get_slot_seat(1, work_area);
                if self.skin == CatBedSkin::CatTree {
                    let mid_y = (y0 + y1) * 0.5;
                    Some(if drop_y <= mid_y { 0 } else { 1 })
                } else {
                    let mid_x = (x0 + x1) * 0.5;
                    Some(if drop_x <= mid_x { 0 } else { 1 })
                }
            }
        }
    }

    #[inline]
    fn active_baked_metrics(&self) -> Option<BakedBedMetrics> {
        self.baked_metrics.filter(|m| {
            m.width == self.canvas_w
                && m.height == self.canvas_h
                && (m.scale - Self::quantize_bed_scale(self.scale)).abs() < 0.001
        })
    }

    #[inline]
    fn effective_baked_scale(&self) -> f32 {
        self.active_baked_metrics()
            .map(|m| m.scale)
            .unwrap_or_else(|| Self::quantize_bed_scale(self.scale))
    }

    // -------------------------------------------------------------------------
    // Pure static geometry helpers (1:1 aligned with v1 CatBoxForm.cs)
    // -------------------------------------------------------------------------

    /// Quantizes `scale` into the exact `0.05` bucket grid used by `cat_bed_baker::scale_bucket`.
    #[inline]
    pub fn quantize_bed_scale(scale: f32) -> f32 {
        (clamp_scale(scale) * 20.0).round() / 20.0
    }

    #[inline]
    pub fn clamp_x_ratio(ratio: f32) -> f32 {
        clamp_x_ratio(ratio)
    }

    #[inline]
    pub const fn resolve_is_double(layout: CatBedLayout, dual_cat_enabled: bool) -> bool {
        matches!(layout, CatBedLayout::Double)
            || (matches!(layout, CatBedLayout::Auto) && dual_cat_enabled)
    }

    #[inline]
    pub fn get_bed_width(skin: CatBedSkin, is_double: bool, scale: f32) -> f32 {
        let s = clamp_scale(scale);
        let base = match skin {
            CatBedSkin::WoodTent => {
                if is_double {
                    186.0
                } else {
                    124.0
                }
            }
            CatBedSkin::FruitJelly => {
                if is_double {
                    182.0
                } else {
                    120.0
                }
            }
            CatBedSkin::CatTree => {
                if is_double {
                    180.0
                } else {
                    124.0
                }
            }
            CatBedSkin::CloudCushion => {
                if is_double {
                    196.0
                } else {
                    126.0
                }
            }
        };
        base * s
    }

    #[inline]
    pub fn get_bed_body_height(skin: CatBedSkin, is_double: bool, scale: f32) -> f32 {
        let s = clamp_scale(scale);
        let base = match skin {
            CatBedSkin::WoodTent => {
                if is_double {
                    132.0
                } else {
                    124.0
                }
            }
            CatBedSkin::FruitJelly => {
                if is_double {
                    116.0
                } else {
                    106.0
                }
            }
            CatBedSkin::CatTree => 150.0,
            CatBedSkin::CloudCushion => {
                if is_double {
                    68.0
                } else {
                    62.0
                }
            }
        };
        base * s
    }

    pub fn compute_canvas_size(skin: CatBedSkin, is_double: bool, scale: f32) -> (u32, u32) {
        let s = clamp_scale(scale);
        let bs = (s * 20.0).round() / 20.0;
        let (min_w, min_h, raw_w, raw_h) = match skin {
            CatBedSkin::WoodTent => (
                184_u32,
                188_u32,
                if is_double { 304.0 } else { 232.0 },
                if is_double { 234.0 } else { 224.0 },
            ),
            CatBedSkin::FruitJelly => (
                180_u32,
                164_u32,
                if is_double { 298.0 } else { 224.0 },
                if is_double { 206.0 } else { 194.0 },
            ),
            CatBedSkin::CatTree => (
                184_u32,
                204_u32,
                if is_double { 292.0 } else { 228.0 },
                if is_double { 234.0 } else { 230.0 },
            ),
            CatBedSkin::CloudCushion => (
                176_u32,
                136_u32,
                if is_double { 308.0 } else { 224.0 },
                if is_double { 168.0 } else { 158.0 },
            ),
        };
        (
            min_w.max((raw_w * bs).ceil() as u32).min(MAX_CANVAS_DIM),
            min_h.max((raw_h * bs).ceil() as u32).min(MAX_CANVAS_DIM),
        )
    }

    pub fn compute_box_geometry(work_area: WorkAreaRect, x_ratio: f32, scale: f32) -> (f32, f32) {
        let wa = resolve_work_area(work_area);
        let r = clamp_x_ratio(x_ratio);
        let s = clamp_scale(scale);
        let center_x = wa.left as f32 + wa.width() as f32 * r;
        let bottom_y = wa.bottom as f32 - 2.0 * s;
        (center_x, bottom_y)
    }

    pub fn compute_window_origin(
        work_area: WorkAreaRect,
        x_ratio: f32,
        scale: f32,
        canvas_w: u32,
        canvas_h: u32,
    ) -> (i32, i32) {
        let s = clamp_scale(scale);
        let baked_s = Self::quantize_bed_scale(s);
        let (center_x, bottom_y) = Self::compute_box_geometry(work_area, x_ratio, s);
        let win_x = (center_x - canvas_w as f32 * 0.5).round() as i32;
        let win_y = (bottom_y - canvas_h as f32 + CANVAS_BOTTOM_MARGIN * baked_s).round() as i32;
        (win_x, win_y)
    }

    pub fn get_base_drag_guard_y(work_area: WorkAreaRect, x_ratio: f32, scale: f32) -> f32 {
        let (_, bottom_y) = Self::compute_box_geometry(work_area, x_ratio, scale);
        let s = clamp_scale(scale);
        bottom_y - BASE_DRAG_GUARD_OFFSET * s
    }

    pub const fn get_world_seat(skin: CatBedSkin, is_double: bool, slot_index: usize) -> (f32, f32, f32) {
        let slot = if slot_index == 1 { 1 } else { 0 };
        if matches!(skin, CatBedSkin::CatTree) {
            if slot == 0 {
                return (if is_double { 28.0 } else { 0.0 }, 94.0, 0.0);
            }
            return (if is_double { -28.0 } else { 0.0 }, 10.0, -2.0);
        }
        let side_off = if is_double { 31.0 } else { 0.0 };
        let wx = if is_double {
            if slot == 0 {
                -side_off
            } else {
                side_off
            }
        } else {
            0.0
        };
        let wy = match skin {
            CatBedSkin::FruitJelly => 10.0,
            CatBedSkin::WoodTent | CatBedSkin::CloudCushion | CatBedSkin::CatTree => 8.0,
        };
        (wx, wy, -2.0)
    }

    /// Computes screen-space cat seat anchor directly from already-baked `BakedBedMetrics`
    /// so the cat's paws align pixel-exact with the quantized baked texture.
    pub fn slot_seat_from_metrics(
        metrics: &BakedBedMetrics,
        is_double: bool,
        slot_index: usize,
        work_area: WorkAreaRect,
        x_ratio: f32,
        cat_scale: f32,
    ) -> (f32, f32) {
        let s = clamp_scale(cat_scale);
        let (win_x, win_y) =
            Self::compute_window_origin(work_area, x_ratio, s, metrics.width, metrics.height);
        let (foot_x, foot_y) = metrics.seat_foot_canvas(is_double, slot_index);
        (
            win_x as f32 + foot_x,
            win_y as f32 + foot_y - CAT_FOOT_PLANE_OFFSET * s,
        )
    }

    pub fn slot_seat_for(
        slot_index: usize,
        work_area: WorkAreaRect,
        x_ratio: f32,
        scale: f32,
        skin: CatBedSkin,
        is_double: bool,
    ) -> (f32, f32) {
        let s = clamp_scale(scale);
        let baked_s = Self::quantize_bed_scale(s);
        let (cw, ch) = Self::compute_canvas_size(skin, is_double, baked_s);
        let (win_x, win_y) = Self::compute_window_origin(work_area, x_ratio, s, cw, ch);
        let canvas_cx = cw as f32 * 0.5;
        let canvas_bottom_y = ch as f32 - CANVAS_BOTTOM_MARGIN * baked_s;
        let s_baked = (baked_s * 0.95).max(0.25);
        let (wx, wy, wz) = Self::get_world_seat(skin, is_double, slot_index);
        let proj_y = (wy * ELEV_RAD.cos() - wz * ELEV_RAD.sin()) * s_baked;
        let foot_x = canvas_cx + wx * s_baked;
        let foot_y = canvas_bottom_y - proj_y;
        (
            win_x as f32 + foot_x,
            win_y as f32 + foot_y - CAT_FOOT_PLANE_OFFSET * s,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn pick_drop_slot_for(
        drop_x: f32,
        drop_y: f32,
        work_area: WorkAreaRect,
        x_ratio: f32,
        scale: f32,
        skin: CatBedSkin,
        is_double: bool,
        occupied_mask: u8,
    ) -> Option<usize> {
        if !is_double {
            return if (occupied_mask & 1) == 0 {
                Some(0)
            } else {
                None
            };
        }
        let free0 = (occupied_mask & 1) == 0;
        let free1 = (occupied_mask & 2) == 0;
        match (free0, free1) {
            (false, false) => None,
            (true, false) => Some(0),
            (false, true) => Some(1),
            (true, true) => {
                let (x0, y0) = Self::slot_seat_for(0, work_area, x_ratio, scale, skin, true);
                let (x1, y1) = Self::slot_seat_for(1, work_area, x_ratio, scale, skin, true);
                if skin == CatBedSkin::CatTree {
                    let mid_y = (y0 + y1) * 0.5;
                    Some(if drop_y <= mid_y { 0 } else { 1 })
                } else {
                    let mid_x = (x0 + x1) * 0.5;
                    Some(if drop_x <= mid_x { 0 } else { 1 })
                }
            }
        }
    }

    // -------------------------------------------------------------------------
    // Internal animation & software premultiplied BGRA compositing
    // -------------------------------------------------------------------------

    #[inline]
    fn sink_target(&self) -> f32 {
        if self.occupied_count > 0 {
            (0.72 + 0.28 * (self.occupied_count as f32 - 1.0)).min(1.0)
        } else {
            0.0
        }
    }

    #[inline]
    fn evaluate_anim_offsets(&self) -> (f32, f32, f32, f32) {
        evaluate_anim_offsets_pure(
            self.wobble_timer,
            self.wobble_dur,
            self.wobble_amp,
            self.bulge_timer,
            self.bulge_dur,
            self.paw_timer,
            self.paw_dur,
            self.scale,
        )
    }

    fn resize_surfaces(&mut self, width: u32, height: u32) -> bool {
        let w = width.max(1);
        let h = height.max(1);
        if w == self.canvas_w
            && h == self.canvas_h
            && self.back_surface.width == w
            && self.back_surface.height == h
            && self.front_surface.width == w
            && self.front_surface.height == h
            && !self.back_surface.dib_bits.is_null()
            && !self.front_surface.dib_bits.is_null()
        {
            return true;
        }
        if atomic_replace_pair(
            &mut self.back_surface,
            &mut self.front_surface,
            || LayeredDibSurface::create(w, h),
            || LayeredDibSurface::create(w, h),
        )
        .is_ok()
        {
            self.canvas_w = w;
            self.canvas_h = h;
            self.dirty = true;
            true
        } else {
            false
        }
    }

    fn cancel_interaction_and_capture(&self) {
        let key = self.back_hwnd;
        BED_STATE.with(|s| {
            if let Some(st) = s.borrow_mut().get_mut(&key) {
                let was_dragging = st.is_dragging;
                let ratio = st.x_ratio;
                st.mouse_down = false;
                st.is_dragging = false;
                st.ignore_next_lbuttonup = false;
                st.last_click_at = None;
                st.releasing_capture = true;
                if was_dragging {
                    st.pending_events
                        .push(CatBedEvent::DragFinished { x_ratio: ratio });
                }
            }
        });
        // Strictly outside BED_STATE borrow: only release capture if this window owns it.
        if unsafe { GetCapture() == key } {
            unsafe {
                let _ = ReleaseCapture();
            }
        }
        BED_STATE.with(|s| {
            if let Some(st) = s.borrow_mut().get_mut(&key) {
                st.releasing_capture = false;
            }
        });
    }

    fn render_back_surface(&mut self, wobble_x: f32, eff_sx: f32, eff_sy: f32) {
        let cw = self.back_surface.width;
        let ch = self.back_surface.height;
        let s = self.scale;
        let baked_s = self.effective_baked_scale();
        let (base_cx, base_bottom) = if let Some(m) = self.active_baked_metrics() {
            (m.center_x + wobble_x, m.bottom_y)
        } else {
            (cw as f32 * 0.5 + wobble_x, ch as f32 - CANVAS_BOTTOM_MARGIN * baked_s)
        };
        let magnet = self.magnet_highlight;
        let bed_w = Self::get_bed_width(self.skin, self.is_double, s);
        let bed_h = Self::get_bed_body_height(self.skin, self.is_double, s);

        let Some(dst) = self.back_surface.pixel_bytes_mut() else {
            return;
        };
        if !has_bgra_capacity(dst, cw, ch) {
            return;
        }
        dst.fill(0);

        if magnet > 0.01 {
            draw_magnet_halo(dst, cw, ch, base_cx, base_bottom, eff_sx, eff_sy, bed_w, bed_h, s, magnet);
        }

        if self.baked_w > 0 && self.baked_h > 0 && !self.back_rgba.is_empty() {
            composite_premul_rgba_to_bgra(
                dst,
                cw,
                ch,
                &self.back_rgba,
                self.baked_w,
                self.baked_h,
                base_cx,
                base_bottom,
                eff_sx,
                eff_sy,
                baked_s,
            );
        }
    }

    fn render_front_surface(&mut self, wobble_x: f32, eff_sx: f32, eff_sy: f32, paw_extend: f32) {
        let cw = self.front_surface.width;
        let ch = self.front_surface.height;
        let s = self.scale;
        let baked_s = self.effective_baked_scale();
        let s_baked = baked_s * 0.95;
        let (base_cx, base_bottom) = if let Some(m) = self.active_baked_metrics() {
            (m.center_x + wobble_x, m.bottom_y)
        } else {
            (cw as f32 * 0.5 + wobble_x, ch as f32 - CANVAS_BOTTOM_MARGIN * baked_s)
        };
        let bed_w = Self::get_bed_width(self.skin, self.is_double, s);

        let Some(dst) = self.front_surface.pixel_bytes_mut() else {
            return;
        };
        if !has_bgra_capacity(dst, cw, ch) {
            return;
        }
        dst.fill(0);

        // Quick pink paw-swipe peeks out BEHIND the 3D SDF front lip.
        if paw_extend > 0.02 {
            let (local_x, local_y) = if self.skin == CatBedSkin::CatTree && (!self.is_double || self.paw_upper_perch) {
                (
                    (if self.is_double { 28.0 * s_baked } else { 0.0 }) + self.paw_side * 20.0 * s_baked,
                    -92.0 * s_baked,
                )
            } else if self.skin == CatBedSkin::CatTree {
                (
                    (if self.is_double { -28.0 * s_baked } else { 0.0 }) + self.paw_side * 16.0 * s_baked,
                    -30.0 * s_baked,
                )
            } else {
                (self.paw_side * bed_w * 0.22, -20.0 * s_baked)
            };
            let paw_cx = base_cx + local_x * eff_sx;
            let paw_cy = base_bottom + local_y * eff_sy;
            draw_paw_swipe(
                dst,
                cw,
                ch,
                paw_cx,
                paw_cy,
                s * (0.5 * (eff_sx + eff_sy)),
                self.paw_dir_x,
                self.paw_dir_y,
                paw_extend,
                self.paw_dark_tabby,
            );
        }

        if self.baked_w > 0 && self.baked_h > 0 && !self.front_rgba.is_empty() {
            composite_premul_rgba_to_bgra(
                dst,
                cw,
                ch,
                &self.front_rgba,
                self.baked_w,
                self.baked_h,
                base_cx,
                base_bottom,
                eff_sx,
                eff_sy,
                baked_s,
            );
        }

        // Side mini night-lamp in unscaled coordinates (WoodTent already glows inside its cave).
        if self.night_warmth > 0.05 && self.skin != CatBedSkin::WoodTent {
            draw_mini_night_lamp(
                dst,
                cw,
                ch,
                s,
                cw as f32 * 0.5 + bed_w * 0.5 + 16.0 * s,
                base_bottom,
                self.night_warmth,
                self.night_time_sec,
            );
        }
    }
}

impl Drop for CatBedWindow {
    fn drop(&mut self) {
        self.cancel_interaction_and_capture();

        let back = self.back_hwnd;
        let front = self.front_hwnd;
        BED_STATE.with(|s| {
            s.borrow_mut().remove(&back);
        });

        // Release GDI DIB/HDC handles before destroying HWNDs.
        self.front_surface.release();
        self.back_surface.release();

        if front != 0 {
            unsafe {
                let _ = DestroyWindow(front);
            }
            self.front_hwnd = 0;
        }
        if back != 0 {
            unsafe {
                let _ = DestroyWindow(back);
            }
            self.back_hwnd = 0;
        }
    }
}

// =============================================================================
// Pure math & Z-order helpers
// =============================================================================

#[inline]
pub fn primary_work_area() -> WorkAreaRect {
    let mut rc = WinRect::default();
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            (&mut rc as *mut WinRect).cast::<c_void>(),
            0,
        )
    };
    if ok != 0 && rc.right > rc.left && rc.bottom > rc.top {
        WorkAreaRect::new(rc.left, rc.top, rc.right, rc.bottom)
    } else {
        WorkAreaRect::new(0, 0, 1920, 1080)
    }
}

#[inline]
fn resolve_work_area(wa: WorkAreaRect) -> WorkAreaRect {
    if wa.is_empty() {
        primary_work_area()
    } else {
        wa
    }
}

#[inline]
fn clamp_x_ratio(ratio: f32) -> f32 {
    if !ratio.is_finite() {
        return 0.80;
    }
    ratio.clamp(MIN_X_RATIO, MAX_X_RATIO)
}

#[inline]
fn clamp_scale(scale: f32) -> f32 {
    if !scale.is_finite() {
        return 0.78;
    }
    scale.clamp(MIN_BED_SCALE, MAX_BED_SCALE)
}

#[inline]
fn clamp01(v: f32) -> f32 {
    if !v.is_finite() {
        return 0.0;
    }
    v.clamp(0.0, 1.0)
}

fn compute_paw_direction(raw_dx: f32, raw_dy: f32) -> (f32, f32, f32) {
    let mut dx = raw_dx;
    let mut dy = raw_dy;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1.0 || !len.is_finite() {
        dx = 0.0;
        dy = -1.0;
    } else {
        dx /= len;
        dy /= len;
    }
    if dy > -0.25 {
        dy = -0.38;
        let renorm = (dx * dx + dy * dy).sqrt();
        if renorm > 0.001 {
            dx /= renorm;
            dy /= renorm;
        }
    }
    let side = (dx * 0.72).clamp(-0.72, 0.72);
    (dx, dy, side)
}

#[allow(clippy::too_many_arguments)]
fn evaluate_anim_offsets_pure(
    wobble_timer: f32,
    wobble_dur: f32,
    wobble_amp: f32,
    bulge_timer: f32,
    bulge_dur: f32,
    paw_timer: f32,
    paw_dur: f32,
    scale: f32,
) -> (f32, f32, f32, f32) {
    let mut wobble_x = 0.0;
    let mut bulge_x = 0.0;
    let mut bulge_y = 0.0;
    let mut paw_extend = 0.0;

    if wobble_timer > 0.0 && wobble_dur > 0.0 {
        let p = (1.0 - wobble_timer / wobble_dur).clamp(0.0, 1.0);
        let env = (1.0 - p) * (1.0 - p);
        wobble_x = (p * PI * 5.0).sin() * 5.0 * scale * wobble_amp * env;
    }
    if bulge_timer > 0.0 && bulge_dur > 0.0 {
        let p = (1.0 - bulge_timer / bulge_dur).clamp(0.0, 1.0);
        let env = (p * PI).sin();
        let pulse = 0.55 + 0.45 * (p * PI * 6.0).sin();
        bulge_x = 0.085 * env * pulse;
        bulge_y = -0.042 * env * pulse;
    }
    if paw_timer > 0.0 && paw_dur > 0.0 {
        let u = (1.0 - paw_timer / paw_dur).clamp(0.0, 1.0);
        if u < 0.38 {
            let t = u / 0.38;
            paw_extend = 1.0 - (1.0 - t) * (1.0 - t);
        } else {
            let t = (u - 0.38) / 0.62;
            paw_extend = (1.0 - t * t).max(0.0);
        }
    }

    (wobble_x, bulge_x, bulge_y, paw_extend)
}

/// Builds the exact bottom-to-top `SetWindowPos(..., HWND_TOPMOST, ...)` execution order.
fn build_z_order_plan(
    bed_visible: bool,
    back_hwnd: isize,
    front_hwnd: isize,
    behind_front_cats: &[isize],
    above_front_cats: &[isize],
    top_overlay_hwnds: &[isize],
) -> Vec<isize> {
    let mut order = Vec::with_capacity(
        2 + behind_front_cats.len() + above_front_cats.len() + top_overlay_hwnds.len(),
    );
    if bed_visible && back_hwnd != 0 && front_hwnd != 0 {
        order.push(back_hwnd);
        for &h in behind_front_cats {
            if h != 0 {
                order.push(h);
            }
        }
        order.push(front_hwnd);
        for &h in above_front_cats {
            if h != 0 {
                order.push(h);
            }
        }
    }
    // Always keep active toy overlays topmost even when the cat bed is hidden.
    for &h in top_overlay_hwnds {
        if h != 0 {
            order.push(h);
        }
    }
    order
}

/// Converts a single premultiplied RGBA8 pixel to a strictly valid premultiplied BGRA8 pixel
/// (`r, g, b <= a`), matching Win32 `UpdateLayeredWindow` (`AC_SRC_ALPHA`).
#[inline]
fn rgba_to_bgra_premul_pixel(rgba: [u8; 4]) -> [u8; 4] {
    let a = rgba[3];
    if a == 0 {
        return [0, 0, 0, 0];
    }
    let r = rgba[0].min(a);
    let g = rgba[1].min(a);
    let b = rgba[2].min(a);
    [b, g, r, a]
}

/// Converts a premultiplied RGBA8 buffer into a premultiplied BGRA8 buffer.
#[cfg(test)]
fn convert_rgba_to_bgra_premul(src_rgba: &[u8], dst_bgra: &mut [u8]) {
    let count = src_rgba.len().min(dst_bgra.len()) / 4;
    for i in 0..count {
        let o = i * 4;
        let px = rgba_to_bgra_premul_pixel([
            src_rgba[o],
            src_rgba[o + 1],
            src_rgba[o + 2],
            src_rgba[o + 3],
        ]);
        dst_bgra[o..o + 4].copy_from_slice(&px);
    }
}

/// Allocates both replacements first and swaps them into `(first, second)` atomically.
/// If either allocation fails, neither target is modified and any allocated temporary drops cleanly.
fn atomic_replace_pair<T, E, F1, F2>(
    first: &mut T,
    second: &mut T,
    alloc_first: F1,
    alloc_second: F2,
) -> Result<(), E>
where
    F1: FnOnce() -> Result<T, E>,
    F2: FnOnce() -> Result<T, E>,
{
    let next_first = alloc_first()?;
    let next_second = alloc_second()?;
    let old_first = core::mem::replace(first, next_first);
    let old_second = core::mem::replace(second, next_second);
    drop(old_first);
    drop(old_second);
    Ok(())
}

/// Validates that `buf` can safely hold a `width × height` 32bpp BGRA/RGBA frame without overflow.
#[inline]
fn has_bgra_capacity(buf: &[u8], width: u32, height: u32) -> bool {
    if width == 0 || height == 0 {
        return false;
    }
    let Some(need) = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(4))
    else {
        return false;
    };
    buf.len() >= need
}

/// Porter-Duff `source-over` blend of premultiplied BGRA pixel onto premultiplied BGRA destination.
#[inline]
fn blend_premul_bgra(dst: &mut [u8], src_b: f32, src_g: f32, src_r: f32, src_a: f32) {
    if dst.len() < 4 || src_a <= 0.001 {
        return;
    }
    let inv = (1.0 - src_a).max(0.0);
    let out_b = (src_b + dst[0] as f32 / 255.0 * inv).clamp(0.0, 1.0);
    let out_g = (src_g + dst[1] as f32 / 255.0 * inv).clamp(0.0, 1.0);
    let out_r = (src_r + dst[2] as f32 / 255.0 * inv).clamp(0.0, 1.0);
    let out_a = (src_a + dst[3] as f32 / 255.0 * inv).clamp(0.0, 1.0);

    let ia = (out_a * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
    let ib = ((out_b * 255.0 + 0.5).clamp(0.0, 255.0) as u8).min(ia);
    let ig = ((out_g * 255.0 + 0.5).clamp(0.0, 255.0) as u8).min(ia);
    let ir = ((out_r * 255.0 + 0.5).clamp(0.0, 255.0) as u8).min(ia);
    dst[0] = ib;
    dst[1] = ig;
    dst[2] = ir;
    dst[3] = ia;
}

/// Composites a premultiplied RGBA8 layer into a premultiplied BGRA8 destination buffer,
/// transforming around `(base_cx, base_bottom)` with `(eff_sx, eff_sy)`.
#[allow(clippy::too_many_arguments)]
fn composite_premul_rgba_to_bgra(
    dst: &mut [u8],
    dst_w: u32,
    dst_h: u32,
    src_rgba: &[u8],
    src_w: u32,
    src_h: u32,
    base_cx: f32,
    base_bottom: f32,
    eff_sx: f32,
    eff_sy: f32,
    scale: f32,
) {
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    let sw = src_w as usize;
    let sh = src_h as usize;
    if !has_bgra_capacity(dst, dst_w, dst_h) || !has_bgra_capacity(src_rgba, src_w, src_h) {
        return;
    }

    // Fast 1:1 path (zero resampling overhead when idle / unscaled).
    let identity = sw == dw
        && sh == dh
        && (eff_sx - 1.0).abs() < 0.001
        && (eff_sy - 1.0).abs() < 0.001
        && (base_cx - dw as f32 * 0.5).abs() < 0.01
        && (base_bottom - (dh as f32 - CANVAS_BOTTOM_MARGIN * scale)).abs() < 0.01;
    if identity {
        for i in 0..(dw * dh) {
            let o = i * 4;
            let px = rgba_to_bgra_premul_pixel([
                src_rgba[o],
                src_rgba[o + 1],
                src_rgba[o + 2],
                src_rgba[o + 3],
            ]);
            if dst[o + 3] == 0 {
                dst[o..o + 4].copy_from_slice(&px);
            } else if px[3] != 0 {
                let sa = px[3] as f32 / 255.0;
                blend_premul_bgra(
                    &mut dst[o..o + 4],
                    px[0] as f32 / 255.0,
                    px[1] as f32 / 255.0,
                    px[2] as f32 / 255.0,
                    sa,
                );
            }
        }
        return;
    }

    let inv_sx = if eff_sx.abs() > 0.01 { 1.0 / eff_sx } else { 1.0 };
    let inv_sy = if eff_sy.abs() > 0.01 { 1.0 / eff_sy } else { 1.0 };
    let src_cx = sw as f32 * 0.5;
    let src_bottom = sh as f32 - CANVAS_BOTTOM_MARGIN * scale * (sh as f32 / dh as f32);

    let max_sx = (sw - 1) as f32;
    let max_sy = (sh - 1) as f32;

    for dy in 0..dh {
        let local_y = (dy as f32 + 0.5 - base_bottom) * inv_sy;
        let fy = src_bottom + local_y - 0.5;
        if fy < -0.5 || fy > max_sy + 0.5 {
            continue;
        }
        let fy_c = fy.clamp(0.0, max_sy);
        let y0 = fy_c.floor() as usize;
        let y1 = (y0 + 1).min(sh - 1);
        let wy = fy_c - y0 as f32;
        let wy0 = 1.0 - wy;

        for dx in 0..dw {
            let local_x = (dx as f32 + 0.5 - base_cx) * inv_sx;
            let fx = src_cx + local_x - 0.5;
            if fx < -0.5 || fx > max_sx + 0.5 {
                continue;
            }
            let fx_c = fx.clamp(0.0, max_sx);
            let x0 = fx_c.floor() as usize;
            let x1 = (x0 + 1).min(sw - 1);
            let wx = fx_c - x0 as f32;
            let wx0 = 1.0 - wx;

            let i00 = (y0 * sw + x0) * 4;
            let i10 = (y0 * sw + x1) * 4;
            let i01 = (y1 * sw + x0) * 4;
            let i11 = (y1 * sw + x1) * 4;

            let w00 = wx0 * wy0;
            let w10 = wx * wy0;
            let w01 = wx0 * wy;
            let w11 = wx * wy;

            let sa = (src_rgba[i00 + 3] as f32 * w00
                + src_rgba[i10 + 3] as f32 * w10
                + src_rgba[i01 + 3] as f32 * w01
                + src_rgba[i11 + 3] as f32 * w11)
                / 255.0;
            if sa <= 0.001 {
                continue;
            }
            let sr = ((src_rgba[i00] as f32 * w00
                + src_rgba[i10] as f32 * w10
                + src_rgba[i01] as f32 * w01
                + src_rgba[i11] as f32 * w11)
                / 255.0)
                .min(sa);
            let sg = ((src_rgba[i00 + 1] as f32 * w00
                + src_rgba[i10 + 1] as f32 * w10
                + src_rgba[i01 + 1] as f32 * w01
                + src_rgba[i11 + 1] as f32 * w11)
                / 255.0)
                .min(sa);
            let sb = ((src_rgba[i00 + 2] as f32 * w00
                + src_rgba[i10 + 2] as f32 * w10
                + src_rgba[i01 + 2] as f32 * w01
                + src_rgba[i11 + 2] as f32 * w11)
                / 255.0)
                .min(sa);

            let o = (dy * dw + dx) * 4;
            blend_premul_bgra(&mut dst[o..o + 4], sb, sg, sr, sa);
        }
    }
}

/// Renders the warm golden magnetic drop halo beneath `back_rgba` (matching `CatBoxForm.DrawMagnetHalo`).
#[allow(clippy::too_many_arguments)]
fn draw_magnet_halo(
    dst: &mut [u8],
    cw: u32,
    ch: u32,
    base_cx: f32,
    base_bottom: f32,
    eff_sx: f32,
    eff_sy: f32,
    bed_w: f32,
    bed_h: f32,
    s: f32,
    magnet: f32,
) {
    let m = clamp01(magnet);
    if m <= 0.01 || !has_bgra_capacity(dst, cw, ch) {
        return;
    }
    let rx = (bed_w + 38.0 * s) * 0.5 * eff_sx;
    let ry = (bed_h + 30.0 * s) * 0.5 * eff_sy;
    if rx < 1.0 || ry < 1.0 {
        return;
    }
    let cy = base_bottom + (-bed_h - 14.0 * s + (bed_h + 30.0 * s) * 0.58) * eff_sy;
    let peak_a = (108.0 / 255.0) * m;

    let min_x = (base_cx - rx).floor().max(0.0) as usize;
    let max_x = ((base_cx + rx).ceil() as usize).min(cw as usize);
    let min_y = (cy - ry).floor().max(0.0) as usize;
    let max_y = ((cy + ry).ceil() as usize).min(ch as usize);
    let dw = cw as usize;

    for y in min_y..max_y {
        let ny = (y as f32 + 0.5 - cy) / ry;
        let ny2 = ny * ny;
        for x in min_x..max_x {
            let nx = (x as f32 + 0.5 - base_cx) / rx;
            let d2 = nx * nx + ny2;
            if d2 >= 1.0 {
                continue;
            }
            let t = 1.0 - d2.sqrt();
            let sa = peak_a * t;
            // Straight amber rgb(255, 212..196, 134..108) premultiplied by sa
            let sr = sa * 1.0;
            let sg = sa * (196.0 + 16.0 * t) / 255.0;
            let sb = sa * (108.0 + 26.0 * t) / 255.0;
            let o = (y * dw + x) * 4;
            blend_premul_bgra(&mut dst[o..o + 4], sb, sg, sr, sa);
        }
    }
}

#[inline]
fn sd_rounded_box(px: f32, py: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - hw + r;
    let qy = (py - cy).abs() - hh + r;
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

#[inline]
fn sd_ellipse(px: f32, py: f32, cx: f32, cy: f32, rx: f32, ry: f32) -> f32 {
    let dx = (px - cx) / rx;
    let dy = (py - cy) / ry;
    let d = (dx * dx + dy * dy).sqrt();
    (d - 1.0) * rx.min(ry)
}

#[inline]
fn smooth_alpha(sd: f32) -> f32 {
    (0.5 - sd).clamp(0.0, 1.0)
}

/// Renders the lightning pink paw-swipe behind the front rim (matching `CatBoxFrontForm.DrawPawSwipe`).
#[allow(clippy::too_many_arguments)]
fn draw_paw_swipe(
    dst: &mut [u8],
    cw: u32,
    ch: u32,
    base_x: f32,
    base_y: f32,
    s: f32,
    dir_x: f32,
    dir_y: f32,
    extend: f32,
    dark_tabby: bool,
) {
    if !has_bgra_capacity(dst, cw, ch) {
        return;
    }
    let dist = 34.0 * s * extend;
    let tip_x = base_x + dir_x * dist;
    let tip_y = base_y + dir_y * dist;
    let ang = dir_y.atan2(dir_x) + PI * 0.5;
    let cos_a = ang.cos();
    let sin_a = ang.sin();

    let pw = 16.0 * s;
    let ph = 24.0 * s * (0.65 + 0.35 * extend);
    let arm_top = -pw * 0.45;
    let arm_h = ph + pw * 0.5;
    let arm_cy = arm_top + arm_h * 0.5;
    let arm_r = (pw * 0.48).min(arm_h * 0.48);
    let outline_w = (1.35 * s).max(1.0);
    let bound = (arm_h + pw + 6.0 * s).ceil();

    let min_x = (tip_x - bound).floor().max(0.0) as usize;
    let max_x = ((tip_x + bound).ceil() as usize).min(cw as usize);
    let min_y = (tip_y - bound).floor().max(0.0) as usize;
    let max_y = ((tip_y + bound).ceil() as usize).min(ch as usize);
    let dw = cw as usize;

    let (fur_main, fur_tip, rim_col) = if dark_tabby {
        (
            [94.0 / 255.0, 86.0 / 255.0, 86.0 / 255.0],
            [68.0 / 255.0, 62.0 / 255.0, 62.0 / 255.0],
            [42.0 / 255.0, 36.0 / 255.0, 36.0 / 255.0],
        )
    } else {
        (
            [222.0 / 255.0, 238.0 / 255.0, 248.0 / 255.0],
            [68.0 / 255.0, 86.0 / 255.0, 114.0 / 255.0],
            [44.0 / 255.0, 58.0 / 255.0, 82.0 / 255.0],
        )
    };
    let pad_col = [174.0 / 255.0, 162.0 / 255.0, 244.0 / 255.0];
    let pad_a = 245.0 / 255.0;

    for y in min_y..max_y {
        let dy = y as f32 + 0.5 - tip_y;
        for x in min_x..max_x {
            let dx = x as f32 + 0.5 - tip_x;
            // Inverse rotate into paw-local space
            let lx = dx * cos_a + dy * sin_a;
            let ly = -dx * sin_a + dy * cos_a;

            let sd_arm = sd_rounded_box(lx, ly, 0.0, arm_cy, pw * 0.5, arm_h * 0.5, arm_r);
            let outer_a = smooth_alpha(sd_arm - outline_w * 0.5);
            if outer_a <= 0.001 {
                continue;
            }

            let o = (y * dw + x) * 4;
            // Rim stroke
            blend_premul_bgra(
                &mut dst[o..o + 4],
                rim_col[0] * outer_a,
                rim_col[1] * outer_a,
                rim_col[2] * outer_a,
                outer_a,
            );

            let fill_a = smooth_alpha(sd_arm + outline_w * 0.5);
            if fill_a > 0.001 {
                let t = ((ly - arm_top) / arm_h).clamp(0.0, 1.0);
                let fb = fur_tip[0] + (fur_main[0] - fur_tip[0]) * t;
                let fg = fur_tip[1] + (fur_main[1] - fur_tip[1]) * t;
                let fr = fur_tip[2] + (fur_main[2] - fur_tip[2]) * t;
                blend_premul_bgra(
                    &mut dst[o..o + 4],
                    fb * fill_a,
                    fg * fill_a,
                    fr * fill_a,
                    fill_a,
                );

                // Pink toe beans & palm pad
                let d_palm = sd_ellipse(lx, ly, 0.0, 0.3 * s, 4.0 * s, 2.8 * s);
                let d_t0 = sd_ellipse(lx, ly, -4.2 * s, -4.6 * s, 1.6 * s, 1.6 * s);
                let d_t1 = sd_ellipse(lx, ly, 0.0, -5.6 * s, 1.6 * s, 1.6 * s);
                let d_t2 = sd_ellipse(lx, ly, 4.2 * s, -4.6 * s, 1.6 * s, 1.6 * s);
                let sd_pad = d_palm.min(d_t0).min(d_t1).min(d_t2);
                let pa = smooth_alpha(sd_pad) * pad_a * fill_a;
                if pa > 0.001 {
                    blend_premul_bgra(
                        &mut dst[o..o + 4],
                        pad_col[0] * pa,
                        pad_col[1] * pa,
                        pad_col[2] * pa,
                        pa,
                    );
                }
            }
        }
    }
}

/// Renders the restrained mini bedside night-lamp (matching `CatBoxForm.DrawMiniNightLamp`).
#[allow(clippy::too_many_arguments)]
fn draw_mini_night_lamp(
    dst: &mut [u8],
    cw: u32,
    ch: u32,
    s: f32,
    base_x: f32,
    base_y: f32,
    warmth: f32,
    time_sec: f32,
) {
    let w = clamp01(warmth);
    if w <= 0.05 || !has_bgra_capacity(dst, cw, ch) {
        return;
    }
    let breath = 0.88 + 0.12 * (time_sec * 1.9).sin();
    let bulb_cx = base_x;
    let bulb_cy = base_y - 11.5 * s;
    let halo_r = 24.0 * s * (0.94 + 0.06 * breath);
    let dw = cw as usize;

    let min_x = (bulb_cx - halo_r).floor().max(0.0) as usize;
    let max_x = ((bulb_cx + halo_r).ceil() as usize).min(cw as usize);
    let min_y = (bulb_cy - halo_r).floor().max(0.0) as usize;
    let max_y = ((base_y + 6.0 * s).max(bulb_cy + halo_r).ceil() as usize).min(ch as usize);

    let base_hw = 5.75 * s;
    let base_hh = 2.6 * s;
    let base_cy = base_y - base_hh;
    let base_pen = (1.0 * s).max(0.8);
    let bulb_r = 5.2 * s;
    let bulb_pen = (0.9 * s).max(0.8);

    for y in min_y..max_y {
        let py = y as f32 + 0.5;
        for x in min_x..max_x {
            let px = x as f32 + 0.5;
            let o = (y * dw + x) * 4;

            // Radial warm halo
            let d = ((px - bulb_cx).powi(2) + (py - bulb_cy).powi(2)).sqrt();
            if d < halo_r {
                let t = 1.0 - d / halo_r;
                let ha = (92.0 / 255.0) * w * breath * t;
                blend_premul_bgra(
                    &mut dst[o..o + 4],
                    ha * (98.0 + 32.0 * t) / 255.0,
                    ha * (186.0 + 22.0 * t) / 255.0,
                    ha,
                    ha,
                );
            }

            // Soft floor bounce ellipse
            let sd_floor = sd_ellipse(px, py, base_x, base_y + 0.2 * s, 11.0 * s, 2.4 * s);
            let fa = smooth_alpha(sd_floor) * (46.0 / 255.0) * w * breath;
            if fa > 0.001 {
                blend_premul_bgra(
                    &mut dst[o..o + 4],
                    fa * 132.0 / 255.0,
                    fa * 208.0 / 255.0,
                    fa,
                    fa,
                );
            }

            // Wooden base
            let sd_base = sd_rounded_box(px, py, base_x, base_cy, base_hw, base_hh, 2.2 * s);
            let ba_out = smooth_alpha(sd_base - base_pen * 0.5) * (242.0 / 255.0) * w;
            if ba_out > 0.001 {
                blend_premul_bgra(
                    &mut dst[o..o + 4],
                    ba_out * 48.0 / 255.0,
                    ba_out * 70.0 / 255.0,
                    ba_out * 98.0 / 255.0,
                    ba_out,
                );
            }
            let ba_in = smooth_alpha(sd_base + base_pen * 0.5) * (242.0 / 255.0) * w;
            if ba_in > 0.001 {
                blend_premul_bgra(
                    &mut dst[o..o + 4],
                    ba_in * 76.0 / 255.0,
                    ba_in * 108.0 / 255.0,
                    ba_in * 146.0 / 255.0,
                    ba_in,
                );
            }

            // Glowing frosted bulb
            let sd_bulb = d - bulb_r;
            let b_out = smooth_alpha(sd_bulb - bulb_pen * 0.5) * (180.0 / 255.0) * w;
            if b_out > 0.001 {
                blend_premul_bgra(
                    &mut dst[o..o + 4],
                    b_out * 106.0 / 255.0,
                    b_out * 174.0 / 255.0,
                    b_out * 224.0 / 255.0,
                    b_out,
                );
            }
            let b_in = smooth_alpha(sd_bulb + bulb_pen * 0.5) * (248.0 / 255.0) * w;
            if b_in > 0.001 {
                blend_premul_bgra(
                    &mut dst[o..o + 4],
                    b_in * 206.0 / 255.0,
                    b_in * 240.0 / 255.0,
                    b_in,
                    b_in,
                );
            }

            // Tiny specular highlight
            let sd_spec = sd_ellipse(
                px,
                py,
                bulb_cx - bulb_r * 0.28,
                bulb_cy - bulb_r * 0.38,
                bulb_r * 0.24,
                bulb_r * 0.18,
            );
            let sp_a = smooth_alpha(sd_spec) * (235.0 / 255.0) * w;
            if sp_a > 0.001 {
                blend_premul_bgra(
                    &mut dst[o..o + 4],
                    sp_a * 244.0 / 255.0,
                    sp_a,
                    sp_a,
                    sp_a,
                );
            }
        }
    }
}

// =============================================================================
// Win32 window registration, style helpers & quick toybox menu
// =============================================================================

fn wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(core::iter::once(0)).collect()
}

fn register_window_class(
    hinstance: isize,
    name: &str,
    style: u32,
    wnd_proc: unsafe extern "system" fn(isize, u32, usize, isize) -> isize,
) {
    let cls_w = wide_z(name);
    let cursor = unsafe { LoadCursorW(0, IDC_ARROW as *const u16) };
    let wc = WndClassExW {
        cb_size: size_of::<WndClassExW>() as u32,
        style,
        lpfn_wnd_proc: Some(wnd_proc),
        cb_cls_extra: 0,
        cb_wnd_extra: 0,
        h_instance: hinstance,
        h_icon: 0,
        h_cursor: cursor,
        hbr_background: 0,
        lpsz_menu_name: core::ptr::null(),
        lpsz_class_name: cls_w.as_ptr(),
        h_icon_sm: 0,
    };
    unsafe {
        let _ = RegisterClassExW(&wc);
    }
}

fn apply_back_transparent_style(hwnd: isize, pass_through: bool) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        let cur = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let next = if pass_through {
            cur | (WS_EX_TRANSPARENT as isize)
        } else {
            cur & !(WS_EX_TRANSPARENT as isize)
        };
        if next != cur {
            let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
        }
    }
}

fn move_window_only(hwnd: isize, x: i32, y: i32) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            0,
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

fn skin_display_name(skin: CatBedSkin, zh: bool) -> &'static str {
    match skin {
        CatBedSkin::CloudCushion => {
            if zh {
                "☁️ 奶油云朵软垫窝"
            } else {
                "☁️ Cloud Cushion Bed"
            }
        }
        CatBedSkin::WoodTent => {
            if zh {
                "⛺ 日式暖木小帐篷"
            } else {
                "⛺ Warm Wood Tent"
            }
        }
        CatBedSkin::FruitJelly => {
            if zh {
                "🍊 软糯大橘子窝"
            } else {
                "🍊 Tangerine Jelly Bed"
            }
        }
        CatBedSkin::CatTree => {
            if zh {
                "🌳 迷你双层猫爬架"
            } else {
                "🌳 Mini 2-Tier Cat Tree"
            }
        }
    }
}

fn layout_label(layout: CatBedLayout, zh: bool) -> &'static str {
    match layout {
        CatBedLayout::Auto => {
            if zh {
                "自动（跟随单双猫）"
            } else {
                "Auto (Follow Cats)"
            }
        }
        CatBedLayout::Single => {
            if zh {
                "单人间"
            } else {
                "Single"
            }
        }
        CatBedLayout::Double => {
            if zh {
                "双人间"
            } else {
                "Double"
            }
        }
    }
}

fn append_str_item(menu: isize, id: usize, text: &str, enabled: bool, checked: bool) {
    let w = wide_z(text);
    let mut flags = MF_STRING;
    if !enabled {
        flags |= MF_GRAYED;
    }
    if checked {
        flags |= MF_CHECKED;
    }
    unsafe {
        let _ = AppendMenuW(menu, flags, id, w.as_ptr());
        let _ = CheckMenuItem(
            menu,
            id as u32,
            if checked { MF_CHECKED } else { MF_UNCHECKED },
        );
    }
}

fn append_separator(menu: isize) {
    unsafe {
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, core::ptr::null());
    }
}

/// Pops up the 1:1 v1 native Win32「桌面快捷玩具盒」menu anchored at cursor position.
/// No `RefCell` borrow is held across `TrackPopupMenu`.
fn show_toybox_menu(hwnd: isize) {
    let Some(ms) = BED_STATE.with(|s| s.borrow().get(&hwnd).map(|st| st.menu_state)) else {
        return;
    };
    let zh = ms.is_chinese;
    let can_play = !ms.paused && !ms.hidden_for_fullscreen;

    let menu = unsafe { CreatePopupMenu() };
    if menu == 0 {
        return;
    }

    // 1. 喂猫条 (2 🐟)
    let treat_label = if ms.treat_active {
        if zh { "收起猫条" } else { "Put Away Treat" }
    } else if zh {
        "🍖 喂一根猫条 (2 🐟)"
    } else {
        "🍖 Feed Treat Stick (2 🐟)"
    };
    append_str_item(
        menu,
        CMD_TREAT_STICK,
        treat_label,
        ms.treat_active || (can_play && ms.fish_treats >= TREAT_STICK_COST),
        ms.treat_active,
    );

    // 2. 激光笔
    let laser_label = if ms.laser_active {
        if zh { "⏹ 关闭激光笔" } else { "⏹ Stop Laser" }
    } else if zh {
        "🔴 激光笔逗猫"
    } else {
        "🔴 Laser Pointer"
    };
    append_str_item(
        menu,
        CMD_LASER_POINTER,
        laser_label,
        ms.laser_active || can_play,
        ms.laser_active,
    );

    // 3. 毛线球
    let yarn_label = if ms.yarn_active {
        if zh { "⏹ 收起毛线球" } else { "⏹ Put Away Yarn" }
    } else if zh {
        "🧶 扔个毛线球"
    } else {
        "🧶 Toss Yarn Ball"
    };
    append_str_item(
        menu,
        CMD_YARN_BALL,
        yarn_label,
        ms.yarn_active || can_play,
        ms.yarn_active,
    );

    // 4. 扔大鱼干
    let fish_label = if ms.fish_tug_active {
        if zh { "⏹ 收起大鱼干" } else { "⏹ Put Away Fish" }
    } else if zh {
        "🐟 扔条大鱼干"
    } else {
        "🐟 Toss Golden Fish"
    };
    append_str_item(
        menu,
        CMD_FISH_TUG,
        fish_label,
        ms.fish_tug_active || can_play,
        ms.fish_tug_active,
    );

    // 5. 贴贴屏幕（播放中显示关闭贴贴屏幕！）
    let glass_label = if ms.screen_glass_playing {
        if zh { "🐾 关闭贴贴屏幕" } else { "🐾 Dismiss Press to Screen" }
    } else if zh {
        "🐾 贴贴屏幕"
    } else {
        "🐾 Press to Screen"
    };
    append_str_item(
        menu,
        CMD_SCREEN_GLASS,
        glass_label,
        ms.screen_glass_playing || can_play,
        ms.screen_glass_playing,
    );

    // 6. 蜘蛛猫爬墙
    let spider_label = if zh { "🕷️ 爬墙翻正" } else { "🕷️ Spider Wall Climb" };
    append_str_item(
        menu,
        CMD_SPIDER_CLIMB,
        spider_label,
        can_play && !ms.spider_active,
        false,
    );

    append_separator(menu);

    // 6b. 2.0 午后阳光光斑 & 番茄专注快捷入口
    let sunbeam_label = if ms.sunbeam_active {
        if zh { "☀️ 收起阳光" } else { "☀️ Put Away Sunbeam" }
    } else if zh {
        "☀️ 洒一束阳光"
    } else {
        "☀️ Summon Sunbeam"
    };
    append_str_item(
        menu,
        CMD_TOGGLE_SUNBEAM,
        sunbeam_label,
        ms.sunbeam_active || can_play,
        ms.sunbeam_active,
    );

    let focus_label = if ms.focus_active {
        if zh { "⏹️ 结束专注" } else { "⏹️ Stop Focus" }
    } else if zh {
        "🍅 陪我专注 25 分钟"
    } else {
        "🍅 Focus 25 min"
    };
    append_str_item(
        menu,
        CMD_TOGGLE_FOCUS_QUICK,
        focus_label,
        ms.focus_active || can_play,
        ms.focus_active,
    );

    append_separator(menu);

    // 7. 换 4 款猫窝皮肤
    let skin_sub = unsafe { CreatePopupMenu() };
    if skin_sub != 0 {
        for (idx, skin) in CatBedSkin::ALL.iter().enumerate() {
            let unlocked = ms.is_skin_unlocked(*skin);
            let price = skin.price();
            let label = if unlocked {
                skin_display_name(*skin, zh).to_owned()
            } else {
                format!("{}  🔒 {}🐟", skin_display_name(*skin, zh), price)
            };
            let enabled = unlocked || ms.fish_treats >= price;
            append_str_item(skin_sub, CMD_SKIN_BASE + idx, &label, enabled, ms.skin == *skin);
        }
        let title = wide_z(if zh { "🎨 切换猫窝皮肤" } else { "🎨 Switch Cat Bed Skin" });
        unsafe {
            let _ = AppendMenuW(menu, MF_POPUP, skin_sub as usize, title.as_ptr());
        }
    }

    // 8. 单双房型
    let layout_sub = unsafe { CreatePopupMenu() };
    if layout_sub != 0 {
        let layouts = [CatBedLayout::Auto, CatBedLayout::Single, CatBedLayout::Double];
        for (idx, layout) in layouts.iter().enumerate() {
            append_str_item(
                layout_sub,
                CMD_LAYOUT_BASE + idx,
                layout_label(*layout, zh),
                true,
                ms.layout == *layout,
            );
        }
        let title = wide_z(if zh { "🏠 猫窝房型" } else { "🏠 Bed Room Layout" });
        unsafe {
            let _ = AppendMenuW(menu, MF_POPUP, layout_sub as usize, title.as_ptr());
        }
    }

    append_separator(menu);

    // 9. 唤出小猫
    let wake_label = if zh { "🐾 叫猫出窝" } else { "🐾 Wake Cats from Bed" };
    append_str_item(menu, CMD_WAKE_CATS, wake_label, ms.occupied_count > 0, false);

    // 10. 打开设置
    let settings_label = if zh { "⚙️ 打开设置" } else { "⚙️ Open Settings" };
    append_str_item(menu, CMD_OPEN_SETTINGS, settings_label, true, false);

    // 11. 隐藏猫窝
    let hide_label = if zh { "🙈 隐藏猫窝" } else { "🙈 Hide Cat Bed" };
    append_str_item(menu, CMD_HIDE_BED, hide_label, true, false);

    let mut pt = WinPoint::default();
    unsafe {
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
    }
    let cmd = unsafe {
        TrackPopupMenu(
            menu,
            TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
            pt.x,
            pt.y,
            0,
            hwnd,
            core::ptr::null(),
        )
    };
    unsafe {
        let _ = PostMessageW(hwnd, WM_NULL, 0, 0);
        let _ = DestroyMenu(menu);
    }

    let ev = match cmd as usize {
        CMD_TREAT_STICK => Some(CatBedEvent::ToggleTreatStick),
        CMD_LASER_POINTER => Some(CatBedEvent::ToggleLaserPointer),
        CMD_YARN_BALL => Some(CatBedEvent::ToggleYarnBall),
        CMD_FISH_TUG => Some(CatBedEvent::ToggleFishTug),
        CMD_SCREEN_GLASS => Some(CatBedEvent::ToggleScreenGlass),
        CMD_SPIDER_CLIMB => Some(CatBedEvent::TriggerSpiderRighting),
        CMD_TOGGLE_SUNBEAM => Some(CatBedEvent::ToggleSunbeam),
        CMD_TOGGLE_FOCUS_QUICK => Some(CatBedEvent::ToggleFocusQuick),
        CMD_WAKE_CATS => Some(CatBedEvent::WakeAllCats),
        CMD_OPEN_SETTINGS => Some(CatBedEvent::OpenSettings),
        CMD_HIDE_BED => Some(CatBedEvent::HideBed),
        id if (CMD_SKIN_BASE..CMD_SKIN_BASE + CatBedSkin::ALL.len()).contains(&id) => {
            Some(CatBedEvent::SelectSkin(CatBedSkin::ALL[id - CMD_SKIN_BASE]))
        }
        CMD_LAYOUT_BASE => Some(CatBedEvent::SelectLayout(CatBedLayout::Auto)),
        id if id == CMD_LAYOUT_BASE + 1 => Some(CatBedEvent::SelectLayout(CatBedLayout::Single)),
        id if id == CMD_LAYOUT_BASE + 2 => Some(CatBedEvent::SelectLayout(CatBedLayout::Double)),
        _ => None,
    };

    if let Some(event) = ev {
        BED_STATE.with(|s| {
            if let Some(st) = s.borrow_mut().get_mut(&hwnd) {
                st.pending_events.push(event);
            }
        });
    }
}

unsafe extern "system" fn front_wnd_proc(
    hwnd: isize,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE,
        WM_NCHITTEST => HTTRANSPARENT,
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn back_wnd_proc(
    hwnd: isize,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE,
        WM_NCHITTEST => {
            let pass_through = BED_STATE.with(|s| {
                s.borrow()
                    .get(&hwnd)
                    .map(|st| st.click_through || !st.visible)
                    .unwrap_or(true)
            });
            if pass_through {
                HTTRANSPARENT
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        WM_LBUTTONDOWN => {
            let mut pt = WinPoint::default();
            let _ = GetCursorPos(&mut pt);
            let can_grab = BED_STATE.with(|s| {
                let mut map = s.borrow_mut();
                let Some(st) = map.get_mut(&hwnd) else {
                    return false;
                };
                if st.click_through || !st.visible {
                    return false;
                }
                let wa = if st.work_area.is_empty() {
                    primary_work_area()
                } else {
                    st.work_area
                };
                st.mouse_down = true;
                st.is_dragging = false;
                st.ignore_next_lbuttonup = false;
                st.drag_start_x = pt.x;
                st.drag_start_y = pt.y;
                st.drag_start_ratio = st.x_ratio;
                st.drag_work_area = wa;
                true
            });
            if can_grab {
                let _ = SetCapture(hwnd);
            }
            0
        }
        WM_MOUSEMOVE => {
            let mut pt = WinPoint::default();
            let _ = GetCursorPos(&mut pt);
            BED_STATE.with(|s| {
                let mut map = s.borrow_mut();
                let Some(st) = map.get_mut(&hwnd) else {
                    return;
                };
                if !st.mouse_down || st.click_through || !st.visible {
                    return;
                }
                let dx = pt.x - st.drag_start_x;
                let dy = pt.y - st.drag_start_y;
                if !st.is_dragging && (dx.abs() > DRAG_THRESHOLD_PX || dy.abs() > DRAG_THRESHOLD_PX)
                {
                    st.is_dragging = true;
                }
                if st.is_dragging && st.drag_work_area.width() > 0 {
                    let next_ratio = clamp_x_ratio(
                        st.drag_start_ratio + dx as f32 / st.drag_work_area.width() as f32,
                    );
                    if (next_ratio - st.x_ratio).abs() > 1e-5 {
                        st.x_ratio = next_ratio;
                        st.pending_events
                            .push(CatBedEvent::Dragged { x_ratio: next_ratio });
                    }
                }
            });
            0
        }
        WM_LBUTTONDBLCLK => {
            let fired = BED_STATE.with(|s| {
                let mut map = s.borrow_mut();
                let Some(st) = map.get_mut(&hwnd) else {
                    return false;
                };
                if st.click_through || !st.visible {
                    return false;
                }
                st.mouse_down = false;
                st.is_dragging = false;
                st.last_click_at = None;
                st.ignore_next_lbuttonup = true;
                st.releasing_capture = true;
                st.pending_events.push(CatBedEvent::DoubleClicked);
                true
            });
            if fired {
                if GetCapture() == hwnd {
                    let _ = ReleaseCapture();
                }
                BED_STATE.with(|s| {
                    if let Some(st) = s.borrow_mut().get_mut(&hwnd) {
                        st.releasing_capture = false;
                    }
                });
            }
            0
        }
        WM_LBUTTONUP => {
            let mut pt = WinPoint::default();
            let _ = GetCursorPos(&mut pt);
            let snapshot = BED_STATE.with(|s| {
                let mut map = s.borrow_mut();
                let Some(st) = map.get_mut(&hwnd) else {
                    return None;
                };
                let ignore = st.ignore_next_lbuttonup;
                let was_down = st.mouse_down;
                let was_dragging = st.is_dragging;
                let ratio = st.x_ratio;
                st.ignore_next_lbuttonup = false;
                st.mouse_down = false;
                st.is_dragging = false;
                st.releasing_capture = true;
                Some((ignore, was_down, was_dragging, ratio))
            });
            if GetCapture() == hwnd {
                let _ = ReleaseCapture();
            }
            BED_STATE.with(|s| {
                if let Some(st) = s.borrow_mut().get_mut(&hwnd) {
                    st.releasing_capture = false;
                    if let Some((ignore, was_down, was_dragging, ratio)) = snapshot {
                        if ignore || !was_down {
                            return;
                        }
                        if was_dragging {
                            st.last_click_at = None;
                            st.pending_events
                                .push(CatBedEvent::DragFinished { x_ratio: ratio });
                        } else if !st.click_through && st.visible {
                            let is_dbl = st
                                .last_click_at
                                .map(|t| t.elapsed().as_millis() <= DOUBLE_CLICK_MS)
                                .unwrap_or(false);
                            if is_dbl {
                                st.last_click_at = None;
                                st.pending_events.push(CatBedEvent::DoubleClicked);
                            } else {
                                st.last_click_at = Some(Instant::now());
                                st.pending_events.push(CatBedEvent::Poked {
                                    click_x: pt.x,
                                    click_y: pt.y,
                                });
                            }
                        }
                    }
                }
            });
            0
        }
        WM_CAPTURECHANGED => {
            BED_STATE.with(|s| {
                let mut map = s.borrow_mut();
                let Some(st) = map.get_mut(&hwnd) else {
                    return;
                };
                if st.releasing_capture {
                    return;
                }
                let was_dragging = st.is_dragging;
                let ratio = st.x_ratio;
                st.mouse_down = false;
                st.is_dragging = false;
                st.ignore_next_lbuttonup = false;
                if was_dragging {
                    st.last_click_at = None;
                    st.pending_events
                        .push(CatBedEvent::DragFinished { x_ratio: ratio });
                }
            });
            0
        }
        WM_RBUTTONUP => {
            let ready = BED_STATE.with(|s| {
                let mut map = s.borrow_mut();
                let Some(st) = map.get_mut(&hwnd) else {
                    return false;
                };
                if st.click_through || !st.visible {
                    return false;
                }
                let was_dragging = st.is_dragging;
                let ratio = st.x_ratio;
                st.mouse_down = false;
                st.is_dragging = false;
                st.ignore_next_lbuttonup = false;
                st.last_click_at = None;
                st.releasing_capture = true;
                if was_dragging {
                    st.pending_events
                        .push(CatBedEvent::DragFinished { x_ratio: ratio });
                }
                true
            });
            if ready {
                if GetCapture() == hwnd {
                    let _ = ReleaseCapture();
                }
                BED_STATE.with(|s| {
                    if let Some(st) = s.borrow_mut().get_mut(&hwnd) {
                        st.releasing_capture = false;
                    }
                });
                show_toybox_menu(hwnd);
            }
            0
        }
        WM_DESTROY => {
            BED_STATE.with(|s| {
                s.borrow_mut().remove(&hwnd);
            });
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// =============================================================================
// Unit tests (pure logic, headless-safe, zero HWND creation)
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn x_ratio_clamping_enforces_bounds_and_non_finite_fallback() {
        assert_eq!(clamp_x_ratio(-1.0), MIN_X_RATIO);
        assert_eq!(clamp_x_ratio(0.0), MIN_X_RATIO);
        assert_eq!(clamp_x_ratio(0.04), 0.04);
        assert_eq!(clamp_x_ratio(0.55), 0.55);
        assert_eq!(clamp_x_ratio(0.96), 0.96);
        assert_eq!(clamp_x_ratio(1.5), MAX_X_RATIO);
        assert_eq!(clamp_x_ratio(f32::NAN), 0.80);
        assert_eq!(clamp_x_ratio(f32::INFINITY), 0.80);
        assert_eq!(clamp_x_ratio(f32::NEG_INFINITY), 0.80);
    }

    #[test]
    fn rgba_to_bgra_premul_swaps_rb_and_enforces_premul_invariant() {
        let src = [
            // Normal premultiplied pixel: R=200, G=120, B=40, A=220
            200, 120, 40, 220,
            // Invalid over-bright input: channels exceed alpha=100 -> clamped to <=100
            255, 180, 90, 100,
            // Fully transparent pixel -> zeroed BGRA
            255, 255, 255, 0,
        ];
        let mut dst = [0_u8; 12];
        convert_rgba_to_bgra_premul(&src, &mut dst);

        assert_eq!(&dst[0..4], &[40, 120, 200, 220]);
        assert_eq!(&dst[4..8], &[90, 100, 100, 100]);
        assert_eq!(&dst[8..12], &[0, 0, 0, 0]);

        for chunk in dst.chunks_exact(4) {
            assert!(chunk[0] <= chunk[3], "B must be <= A");
            assert!(chunk[1] <= chunk[3], "G must be <= A");
            assert!(chunk[2] <= chunk[3], "R must be <= A");
        }
    }

    #[test]
    fn wobble_bulge_and_paw_animations_decay_cleanly_to_zero() {
        let (wx_mid, bx_mid, by_mid, paw_mid) =
            evaluate_anim_offsets_pure(0.30, 0.45, 1.0, 0.36, 0.72, 0.1736, 0.28, 1.0);
        assert!(wx_mid.abs() > 0.01, "wobble should move during playback");
        assert!(bx_mid.abs() > 0.001 || by_mid.abs() > 0.001, "bulge should deform mid-cycle");
        assert!(paw_mid > 0.9, "paw swipe should peak near u=0.38");

        // Fully decayed at timer == 0.0
        let (wx_end, bx_end, by_end, paw_end) =
            evaluate_anim_offsets_pure(0.0, 0.45, 1.0, 0.0, 0.72, 0.0, 0.28, 1.0);
        assert_eq!(wx_end, 0.0);
        assert_eq!(bx_end, 0.0);
        assert_eq!(by_end, 0.0);
        assert_eq!(paw_end, 0.0);
    }

    #[test]
    fn sandwich_z_order_plan_and_hidden_overlay_invariant() {
        // Visible bed: back -> behind cats -> front -> above cats -> active toy overlays
        let plan = build_z_order_plan(true, 10, 20, &[101, 102], &[201], &[301, 302]);
        assert_eq!(plan, vec![10, 101, 102, 20, 201, 301, 302]);

        // Hidden bed: toy overlays are STILL unconditionally placed topmost
        let hidden_plan = build_z_order_plan(false, 10, 20, &[101], &[201], &[301, 0, 302]);
        assert_eq!(hidden_plan, vec![301, 302]);
    }

    #[test]
    fn box_geometry_slot_seats_and_drop_slot_picker_match_v1() {
        let wa = WorkAreaRect::new(0, 0, 1920, 1040);
        let (cx, by) = CatBedWindow::compute_box_geometry(wa, 0.80, 0.78);
        assert!((cx - 1536.0).abs() < 0.01);
        assert!((by - (1040.0 - 2.0 * 0.78)).abs() < 0.01);

        // Single room rejects when occupied
        assert_eq!(
            CatBedWindow::pick_drop_slot_for(cx, by, wa, 0.80, 0.78, CatBedSkin::CloudCushion, false, 0),
            Some(0)
        );
        assert_eq!(
            CatBedWindow::pick_drop_slot_for(cx, by, wa, 0.80, 0.78, CatBedSkin::CloudCushion, false, 1),
            None
        );

        // Double CloudCushion chooses left vs right horizontally
        assert_eq!(
            CatBedWindow::pick_drop_slot_for(cx - 50.0, by, wa, 0.80, 0.78, CatBedSkin::CloudCushion, true, 0),
            Some(0)
        );
        assert_eq!(
            CatBedWindow::pick_drop_slot_for(cx + 50.0, by, wa, 0.80, 0.78, CatBedSkin::CloudCushion, true, 0),
            Some(1)
        );

        // Double CatTree chooses 2F (slot 0) vs 1F (slot 1) vertically
        let (_, y_top) = CatBedWindow::slot_seat_for(0, wa, 0.80, 0.78, CatBedSkin::CatTree, true);
        let (_, y_bot) = CatBedWindow::slot_seat_for(1, wa, 0.80, 0.78, CatBedSkin::CatTree, true);
        assert!(y_top < y_bot);
        assert_eq!(
            CatBedWindow::pick_drop_slot_for(cx, y_top, wa, 0.80, 0.78, CatBedSkin::CatTree, true, 0),
            Some(0)
        );
        assert_eq!(
            CatBedWindow::pick_drop_slot_for(cx, y_bot, wa, 0.80, 0.78, CatBedSkin::CatTree, true, 0),
            Some(1)
        );
        assert_eq!(
            CatBedWindow::pick_drop_slot_for(cx, y_bot, wa, 0.80, 0.78, CatBedSkin::CatTree, true, 0b11),
            None
        );
    }

    #[test]
    fn menu_state_free_skin_is_always_unlocked() {
        let state = CatBedMenuState {
            unlocked_skins: [false, false, false, false],
            ..CatBedMenuState::default()
        };
        assert!(state.is_skin_unlocked(CatBedSkin::CloudCushion));
        assert!(!state.is_skin_unlocked(CatBedSkin::WoodTent));
        assert!(!state.is_skin_unlocked(CatBedSkin::FruitJelly));
        assert!(!state.is_skin_unlocked(CatBedSkin::CatTree));
        assert!(!state.sunbeam_active);
        assert!(!state.focus_active);
    }

    #[test]
    fn canvas_size_and_origin_respect_minimums_and_overhang() {
        let (cw, ch) = CatBedWindow::compute_canvas_size(CatBedSkin::CloudCushion, false, 0.50);
        assert!(cw >= 176);
        assert!(ch >= 136);

        let wa = WorkAreaRect::new(0, 0, 1920, 1040);
        let (ox, oy) = CatBedWindow::compute_window_origin(wa, 0.50, 1.0, cw, ch);
        assert_eq!(ox, (960.0 - cw as f32 * 0.5).round() as i32);
        assert_eq!(oy, ((1040.0 - 2.0) - ch as f32 + 28.0).round() as i32);
    }

    #[test]
    fn atomic_surface_pair_replace_keeps_originals_when_second_alloc_fails() {
        let mut back = (100u32, 80u32, "old_back");
        let mut front = (100u32, 80u32, "old_front");

        let res = atomic_replace_pair(
            &mut back,
            &mut front,
            || Ok((200u32, 160u32, "new_back")),
            || Err("front DIB alloc failed"),
        );
        assert!(res.is_err());
        // Neither surface was modified on partial failure!
        assert_eq!(back, (100, 80, "old_back"));
        assert_eq!(front, (100, 80, "old_front"));

        let ok = atomic_replace_pair(
            &mut back,
            &mut front,
            || Ok::<_, &str>((200u32, 160u32, "new_back")),
            || Ok::<_, &str>((200u32, 160u32, "new_front")),
        );
        assert!(ok.is_ok());
        assert_eq!(back, (200, 160, "new_back"));
        assert_eq!(front, (200, 160, "new_front"));
    }

    #[test]
    fn compositing_entry_points_guard_undersized_and_overflow_buffers() {
        let mut tiny = vec![0u8; 12]; // far smaller than 64x64x4
        let valid_src = vec![200u8; 16 * 16 * 4];

        // None of these may panic even when dst is undersized or dimensions overflow.
        composite_premul_rgba_to_bgra(
            &mut tiny, 64, 64, &valid_src, 16, 16, 32.0, 48.0, 1.0, 1.0, 1.0,
        );
        composite_premul_rgba_to_bgra(
            &mut tiny,
            u32::MAX,
            u32::MAX,
            &valid_src,
            16,
            16,
            32.0,
            48.0,
            1.0,
            1.0,
            1.0,
        );
        draw_magnet_halo(&mut tiny, 64, 64, 32.0, 48.0, 1.0, 1.0, 120.0, 60.0, 1.0, 1.0);
        draw_paw_swipe(&mut tiny, 64, 64, 32.0, 32.0, 1.0, 0.0, -1.0, 0.9, false);
        draw_mini_night_lamp(&mut tiny, 64, 64, 1.0, 32.0, 48.0, 0.9, 1.0);

        assert!(tiny.iter().all(|&b| b == 0));
        assert!(!has_bgra_capacity(&tiny, 64, 64));
        assert!(!has_bgra_capacity(&tiny, 0, 64));
        assert!(!has_bgra_capacity(&tiny, u32::MAX, 4));
        assert!(has_bgra_capacity(&vec![0u8; 4 * 4 * 4], 4, 4));
    }

    #[test]
    fn slot_seat_from_metrics_eliminates_quantization_drift_and_supports_hidpi_scale() {
        let wa = WorkAreaRect::new(0, 0, 1920, 1040);
        let scale = 0.78_f32;
        let baked_s = CatBedWindow::quantize_bed_scale(scale);
        assert!((baked_s - 0.80).abs() < 1e-6);

        let (cw, ch) = CatBedWindow::compute_canvas_size(CatBedSkin::CatTree, true, baked_s);
        let cx = cw as f32 * 0.5;
        let bottom_y = ch as f32 - CANVAS_BOTTOM_MARGIN * baked_s;
        let bake_scale = (baked_s * 0.95).max(0.25);
        let project = |slot: usize| -> (f32, f32) {
            let (wx, wy, wz) = CatBedWindow::get_world_seat(CatBedSkin::CatTree, true, slot);
            let proj_y = (wy * ELEV_RAD.cos() - wz * ELEV_RAD.sin()) * bake_scale;
            (cx + wx * bake_scale, bottom_y - proj_y)
        };
        let metrics = BakedBedMetrics {
            width: cw,
            height: ch,
            scale: baked_s,
            center_x: cx,
            bottom_y,
            seat_single_foot_canvas: project(0),
            seat_slot0_foot_canvas: project(0),
            seat_slot1_foot_canvas: project(1),
        };

        for slot in [0usize, 1usize] {
            let from_metrics = CatBedWindow::slot_seat_from_metrics(&metrics, true, slot, wa, 0.80, scale);
            let from_static = CatBedWindow::slot_seat_for(slot, wa, 0.80, scale, CatBedSkin::CatTree, true);
            assert!((from_metrics.0 - from_static.0).abs() < 1e-4);
            assert!((from_metrics.1 - from_static.1).abs() < 1e-4);
        }

        // Verify HiDPI scale up to 2.50 is not clamped down to 1.50 and stays within MAX_CANVAS_DIM.
        assert!((CatBedWindow::quantize_bed_scale(2.00) - 2.00).abs() < 1e-6);
        assert!((CatBedWindow::quantize_bed_scale(2.50) - 2.50).abs() < 1e-6);
        let (hi_w, hi_h) = CatBedWindow::compute_canvas_size(CatBedSkin::CloudCushion, true, 2.50);
        assert!(hi_w > 500 && hi_w <= MAX_CANVAS_DIM);
        assert!(hi_h > 300 && hi_h <= MAX_CANVAS_DIM);
    }
}
