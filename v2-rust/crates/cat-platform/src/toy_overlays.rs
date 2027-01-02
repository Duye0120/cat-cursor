//! 100% click-through floating toy & micro-weather vector overlays built on
//! pure Win32 `UpdateLayeredWindow` + zero-dependency pure-Rust anti-aliased
//! SDF premultiplied-BGRA rasterization.
//!
//! Design guarantees:
//! - Permanent `WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`
//!   plus `WM_NCHITTEST -> HTTRANSPARENT`: never steals focus, never blocks clicks.
//! - Hidden overlays call `ShowWindow(SW_HIDE)` and perform zero redraws (0 CPU).
//! - Every pixel write goes through a single Porter-Duff premultiplied blender
//!   guaranteeing `b <= a && g <= a && r <= a` with zero rounding violations.
//! - Decoupled plain geometry parameter structs: zero coupling to `cat-core/src/toys.rs`.
//! - Strict handle teardown order in `Drop`: restore `old_obj` -> `DeleteObject(HBITMAP)`
//!   -> `DeleteDC(mem_dc)` -> `ReleaseDC(screen_dc)` -> `DestroyWindow(hwnd)`.

use core::f32::consts::PI;
use core::ffi::c_void;
use core::mem::size_of;
use core::ptr;

use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HANDLE, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
    HBITMAP, HDC, HGDIOBJ,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, ShowWindow,
    UpdateLayeredWindow, HTTRANSPARENT, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WM_NCHITTEST,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    WS_POPUP,
};

// ============================================================================
// Canvas & animation constants
// ============================================================================

/// Treat stick floating overlay dimensions (px).
pub const TREAT_CANVAS_W: u32 = 160;
pub const TREAT_CANVAS_H: u32 = 160;

/// Red laser dot floating overlay dimensions (px).
pub const LASER_CANVAS_W: u32 = 128;
pub const LASER_CANVAS_H: u32 = 128;
/// Maximum fading afterimage trail points behind the laser dot.
pub const LASER_MAX_TRAIL: usize = 4;
/// Maximum trail age before fading completely (seconds).
pub const LASER_MAX_TRAIL_AGE: f32 = 0.14;

/// Yarn ball floating overlay dimensions (px).
pub const YARN_CANVAS_W: u32 = 160;
pub const YARN_CANVAS_H: u32 = 160;
/// Number of trailing elastic yarn tail nodes.
pub const YARN_TAIL_NODES: usize = 4;

/// Golden dried fish tug-of-war default & ceiling dimensions (px).
pub const FISH_TUG_DEFAULT_W: u32 = 220;
pub const FISH_TUG_DEFAULT_H: u32 = 140;
pub const FISH_TUG_MAX_W: u32 = 780;
pub const FISH_TUG_MAX_H: u32 = 260;
/// Maximum flying golden fish crumb particles.
pub const FISH_MAX_CRUMBS: usize = 12;

/// Screen-glass fourth-wall mist & paw-print overlay dimensions (px).
pub const GLASS_CANVAS_W: u32 = 420;
pub const GLASS_CANVAS_H: u32 = 360;
pub const GLASS_BEAT1_END: f32 = 0.30;
pub const GLASS_PAW_STAMP_1_TIME: f32 = 0.65;
pub const GLASS_PAW_STAMP_2_TIME: f32 = 1.02;
pub const GLASS_BEAT2_END: f32 = 1.80;
pub const GLASS_CAT_SLIDE_END: f32 = 2.65;
pub const GLASS_TOTAL_DURATION: f32 = 3.85;

/// `Ctrl+V` tossed mini dried fish overlay dimensions & timings.
pub const CLIP_FISH_CANVAS_W: u32 = 120;
pub const CLIP_FISH_CANVAS_H: u32 = 120;
pub const CLIP_FLIGHT_DURATION: f32 = 0.28;
pub const CLIP_BURST_DURATION: f32 = 0.32;
pub const CLIP_TOTAL_DURATION: f32 = CLIP_FLIGHT_DURATION + CLIP_BURST_DURATION;

// ============================================================================
// Pure Win32 permanent click-through layered sprite window base
// ============================================================================

/// Permanent click-through, non-activating, topmost Win32 layered window backed
/// by a top-down 32bpp premultiplied-BGRA DIB section.
pub struct LayeredSpriteWindow {
    hwnd: HWND,
    screen_dc: HDC,
    mem_dc: HDC,
    h_dib: HBITMAP,
    h_old_obj: HGDIOBJ,
    dib_bits: *mut u8,
    width: u32,
    height: u32,
    visible: bool,
}

impl LayeredSpriteWindow {
    /// Creates a new hidden layered sprite window with an initial top-down BGRA surface.
    pub fn create(width: u32, height: u32) -> windows::core::Result<Self> {
        let w = width.max(1);
        let h = height.max(1);
        let class_name = w!("CatCursorV2ToyOverlay");
        let hinstance = unsafe { GetModuleHandleW(None)? };
        let wc = WNDCLASSW {
            lpfnWndProc: Some(toy_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            ..Default::default()
        };
        unsafe {
            let _ = RegisterClassW(&wc);
        }

        let ex_style = WS_EX_LAYERED
            | WS_EX_TRANSPARENT
            | WS_EX_TOPMOST
            | WS_EX_TOOLWINDOW
            | WS_EX_NOACTIVATE;

        let hwnd = unsafe {
            CreateWindowExW(
                ex_style,
                class_name,
                w!("CatCursor 2.0 Toy"),
                WS_POPUP,
                0,
                0,
                w as i32,
                h as i32,
                None,
                None,
                hinstance,
                None,
            )?
        };

        let mut win = Self {
            hwnd,
            screen_dc: HDC::default(),
            mem_dc: HDC::default(),
            h_dib: HBITMAP::default(),
            h_old_obj: HGDIOBJ::default(),
            dib_bits: ptr::null_mut(),
            width: 0,
            height: 0,
            visible: false,
        };
        if let Err(err) = win.ensure_size(w, h) {
            return Err(err);
        }
        Ok(win)
    }

    /// Ensures the backing DIB section matches `(width, height)`.
    /// Returns `Ok(true)` if the surface was newly allocated or resized.
    pub fn ensure_size(&mut self, width: u32, height: u32) -> windows::core::Result<bool> {
        let w = width.max(1);
        let h = height.max(1);
        if self.width == w
            && self.height == h
            && !self.mem_dc.0.is_null()
            && !self.h_dib.0.is_null()
            && !self.dib_bits.is_null()
        {
            return Ok(false);
        }

        // Guard byte-size multiplication before allocating a DIB.
        let _ = (w as usize)
            .checked_mul(h as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or_else(windows::core::Error::from_win32)?;

        self.release_surface();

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
                biHeight: -(h as i32), // top-down DIB matches row-major pixel order
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bits: *mut c_void = ptr::null_mut();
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

        let h_old_obj = unsafe { SelectObject(mem_dc, HGDIOBJ(h_dib.0)) };
        self.screen_dc = screen_dc;
        self.mem_dc = mem_dc;
        self.h_dib = h_dib;
        self.h_old_obj = h_old_obj;
        self.dib_bits = bits as *mut u8;
        self.width = w;
        self.height = h;
        Ok(true)
    }

    /// Returns the mutable premultiplied-BGRA pixel slice (`width * height * 4` bytes).
    #[inline]
    pub fn pixels_mut(&mut self) -> Option<&mut [u8]> {
        if self.dib_bits.is_null() || self.width == 0 || self.height == 0 {
            return None;
        }
        let len = (self.width as usize)
            .checked_mul(self.height as usize)
            .and_then(|px| px.checked_mul(4))?;
        Some(unsafe { core::slice::from_raw_parts_mut(self.dib_bits, len) })
    }

    /// Presents the backing DIB at screen coordinate `(win_x, win_y)` with `global_alpha`.
    pub fn present_at(
        &mut self,
        win_x: i32,
        win_y: i32,
        global_alpha: u8,
    ) -> windows::core::Result<()> {
        if self.hwnd.0.is_null() || self.mem_dc.0.is_null() || self.width == 0 || self.height == 0 {
            return Ok(());
        }
        if !self.visible {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
            self.visible = true;
        }
        let dst_pt = POINT { x: win_x, y: win_y };
        let src_pt = POINT { x: 0, y: 0 };
        let sz = SIZE {
            cx: self.width as i32,
            cy: self.height as i32,
        };
        let bf = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: global_alpha,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            UpdateLayeredWindow(
                self.hwnd,
                self.screen_dc,
                Some(&dst_pt),
                Some(&sz),
                self.mem_dc,
                Some(&src_pt),
                COLORREF(0),
                Some(&bf),
                ULW_ALPHA,
            )
        }
    }

    /// Hides the window immediately (`SW_HIDE`) so it consumes zero redraws / zero CPU.
    pub fn hide(&mut self) {
        if self.visible && !self.hwnd.0.is_null() {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            self.visible = false;
        }
    }

    #[inline]
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    #[inline]
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    #[inline]
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn release_surface(&mut self) {
        if !self.mem_dc.0.is_null() {
            if !self.h_old_obj.0.is_null() {
                unsafe {
                    let _ = SelectObject(self.mem_dc, self.h_old_obj);
                }
                self.h_old_obj = HGDIOBJ::default();
            }
            if !self.h_dib.0.is_null() {
                unsafe {
                    let _ = DeleteObject(HGDIOBJ(self.h_dib.0));
                }
                self.h_dib = HBITMAP::default();
            }
            unsafe {
                let _ = DeleteDC(self.mem_dc);
            }
            self.mem_dc = HDC::default();
        }
        if !self.screen_dc.0.is_null() {
            unsafe {
                let _ = ReleaseDC(None, self.screen_dc);
            }
            self.screen_dc = HDC::default();
        }
        self.dib_bits = ptr::null_mut();
        self.width = 0;
        self.height = 0;
    }
}

impl Drop for LayeredSpriteWindow {
    fn drop(&mut self) {
        self.release_surface();
        if !self.hwnd.0.is_null() {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
            self.hwnd = HWND::default();
        }
    }
}

unsafe extern "system" fn toy_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// ============================================================================
// Pure-Rust premultiplied BGRA anti-aliased SDF rasterizer
// ============================================================================

/// Pixel-aligned dirty rectangle used by `WeatherOverlay` to clear only last
/// frame's particle bounding boxes instead of doing a full-screen clear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DirtyRect {
    pub x0: u32,
    pub y0: u32,
    pub x1: u32,
    pub y1: u32,
}

#[derive(Debug, Clone, Copy)]
struct Rgba {
    r: f32,
    g: f32,
    b: f32,
    a: f32,
}

impl Rgba {
    #[inline]
    const fn from_u8(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: a as f32 / 255.0,
        }
    }

    #[inline]
    fn with_alpha_mul(self, mul: f32) -> Self {
        Self {
            r: self.r,
            g: self.g,
            b: self.b,
            a: (self.a * mul).clamp(0.0, 1.0),
        }
    }
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn lerp_rgba(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let u = t.clamp(0.0, 1.0);
    Rgba {
        r: lerp(a.r, b.r, u),
        g: lerp(a.g, b.g, u),
        b: lerp(a.b, b.b, u),
        a: lerp(a.a, b.a, u),
    }
}

#[inline]
fn cov_from_sd(sd: f32) -> f32 {
    (0.5 - sd).clamp(0.0, 1.0)
}

#[inline]
fn float_to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[inline]
fn ease_out_back(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0) - 1.0;
    const C1: f32 = 1.70158;
    const C3: f32 = C1 + 1.0;
    1.0 + C3 * x * x * x + C1 * x * x
}

#[inline]
fn rotate_pt(x: f32, y: f32, cos_a: f32, sin_a: f32) -> (f32, f32) {
    (x * cos_a - y * sin_a, x * sin_a + y * cos_a)
}

#[inline]
fn eval_cubic_bezier(
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    p3: (f32, f32),
    t: f32,
) -> (f32, f32) {
    let mt = 1.0 - t;
    let mt2 = mt * mt;
    let t2 = t * t;
    let a = mt2 * mt;
    let b = 3.0 * mt2 * t;
    let c = 3.0 * mt * t2;
    let d = t2 * t;
    (
        a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0,
        a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1,
    )
}

fn push_cubic_samples(
    out: &mut Vec<(f32, f32)>,
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    p3: (f32, f32),
    steps: usize,
) {
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        out.push(eval_cubic_bezier(p0, p1, p2, p3, t));
    }
}

fn sd_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let bb = bax * bax + bay * bay;
    let h = if bb > 1.0e-8 {
        ((pax * bax + pay * bay) / bb).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let dx = pax - bax * h;
    let dy = pay - bay * h;
    (dx * dx + dy * dy).sqrt()
}

fn sd_rounded_box(px: f32, py: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let rr = r.clamp(0.0, hx.min(hy).max(0.0));
    let qx = px.abs() - hx + rr;
    let qy = py.abs() - hy + rr;
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - rr
}

/// Approximate Euclidean SDF for an axis-aligned ellipse `(rx, ry)` using first-order
/// gradient normalization (gives crisp, uniform 1px anti-aliasing even at high aspect ratios).
fn sd_ellipse_local(px: f32, py: f32, rx: f32, ry: f32) -> f32 {
    if rx <= 1.0e-4 || ry <= 1.0e-4 {
        return 1.0e6;
    }
    let nx = px / rx;
    let ny = py / ry;
    let k0 = (nx * nx + ny * ny).sqrt();
    if k0 <= 1.0e-6 {
        return -rx.min(ry);
    }
    let gx = nx / rx;
    let gy = ny / ry;
    let k1 = (gx * gx + gy * gy).sqrt();
    if k1 <= 1.0e-6 {
        return -rx.min(ry);
    }
    k0 * (k0 - 1.0) / k1
}

/// Exact signed distance to a closed polygon (supports concave shapes such as fish tails & stars).
fn sd_polygon(px: f32, py: f32, pts: &[(f32, f32)]) -> f32 {
    let n = pts.len();
    if n < 3 {
        return 1.0e6;
    }
    let dx0 = px - pts[0].0;
    let dy0 = py - pts[0].1;
    let mut d2 = dx0 * dx0 + dy0 * dy0;
    let mut s = 1.0f32;
    let mut j = n - 1;
    for i in 0..n {
        let vi = pts[i];
        let vj = pts[j];
        let ex = vj.0 - vi.0;
        let ey = vj.1 - vi.1;
        let wx = px - vi.0;
        let wy = py - vi.1;
        let ee = ex * ex + ey * ey;
        if ee > 1.0e-8 {
            let t = ((wx * ex + wy * ey) / ee).clamp(0.0, 1.0);
            let bx = wx - ex * t;
            let by = wy - ey * t;
            let cand = bx * bx + by * by;
            if cand < d2 {
                d2 = cand;
            }
        }
        let c0 = py >= vi.1;
        let c1 = py < vj.1;
        let c2 = ex * wy > ey * wx;
        if (c0 && c1 && c2) || (!c0 && !c1 && !c2) {
            s = -s;
        }
        j = i;
    }
    s * d2.sqrt()
}

fn dist_to_polyline(px: f32, py: f32, pts: &[(f32, f32)], closed: bool) -> f32 {
    let n = pts.len();
    if n == 0 {
        return 1.0e6;
    }
    if n == 1 {
        let dx = px - pts[0].0;
        let dy = py - pts[0].1;
        return (dx * dx + dy * dy).sqrt();
    }
    let mut best = 1.0e6f32;
    let count = if closed { n } else { n - 1 };
    for i in 0..count {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        let d = sd_segment(px, py, a.0, a.1, b.0, b.1);
        if d < best {
            best = d;
        }
    }
    best
}

fn clamp_bbox(
    w: usize,
    h: usize,
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
) -> Option<(usize, usize, usize, usize)> {
    if !min_x.is_finite()
        || !min_y.is_finite()
        || !max_x.is_finite()
        || !max_y.is_finite()
        || w == 0
        || h == 0
    {
        return None;
    }
    let x0 = (min_x.floor() as i32).clamp(0, w as i32) as usize;
    let y0 = (min_y.floor() as i32).clamp(0, h as i32) as usize;
    let x1 = (max_x.ceil() as i32).clamp(0, w as i32) as usize;
    let y1 = (max_y.ceil() as i32).clamp(0, h as i32) as usize;
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    Some((x0, y0, x1, y1))
}

fn poly_bounds(pts: &[(f32, f32)]) -> Option<(f32, f32, f32, f32)> {
    let first = *pts.first()?;
    let mut min_x = first.0;
    let mut max_x = first.0;
    let mut min_y = first.1;
    let mut max_y = first.1;
    for &(x, y) in pts.iter().skip(1) {
        if x < min_x {
            min_x = x;
        }
        if x > max_x {
            max_x = x;
        }
        if y < min_y {
            min_y = y;
        }
        if y > max_y {
            max_y = y;
        }
    }
    Some((min_x, min_y, max_x, max_y))
}

/// Safe premultiplied-BGRA drawing surface wrapping either a live DIB slice or a test buffer.
struct Canvas<'a> {
    buf: &'a mut [u8],
    w: usize,
    h: usize,
}

impl<'a> Canvas<'a> {
    fn new(buf: &'a mut [u8], w: usize, h: usize) -> Option<Self> {
        let need = w.checked_mul(h)?.checked_mul(4)?;
        if w == 0 || h == 0 || buf.len() < need {
            return None;
        }
        Some(Self {
            buf: &mut buf[..need],
            w,
            h,
        })
    }

    #[inline]
    fn clear(&mut self) {
        self.buf.fill(0);
    }

    fn clear_rect(&mut self, r: DirtyRect) {
        let x0 = (r.x0 as usize).min(self.w);
        let y0 = (r.y0 as usize).min(self.h);
        let x1 = (r.x1 as usize).min(self.w);
        let y1 = (r.y1 as usize).min(self.h);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let row_bytes = (x1 - x0) * 4;
        for y in y0..y1 {
            let start = (y * self.w + x0) * 4;
            self.buf[start..start + row_bytes].fill(0);
        }
    }

    /// Porter-Duff source-over blend on premultiplied BGRA pixels.
    /// Guarantees `b <= a && g <= a && r <= a` after rounding for every single pixel.
    #[inline]
    fn blend_px(&mut self, x: usize, y: usize, col: Rgba, coverage: f32) {
        let sa = (col.a * coverage).clamp(0.0, 1.0);
        if sa <= 1.0 / 512.0 {
            return;
        }
        let sr = col.r.clamp(0.0, 1.0) * sa;
        let sg = col.g.clamp(0.0, 1.0) * sa;
        let sb = col.b.clamp(0.0, 1.0) * sa;

        let idx = (y * self.w + x) * 4;
        let db = self.buf[idx] as f32 / 255.0;
        let dg = self.buf[idx + 1] as f32 / 255.0;
        let dr = self.buf[idx + 2] as f32 / 255.0;
        let da = self.buf[idx + 3] as f32 / 255.0;

        let inv = 1.0 - sa;
        let oa = sa + da * inv;
        let or = sr + dr * inv;
        let og = sg + dg * inv;
        let ob = sb + db * inv;

        let a_u8 = float_to_u8(oa);
        self.buf[idx] = float_to_u8(ob).min(a_u8);
        self.buf[idx + 1] = float_to_u8(og).min(a_u8);
        self.buf[idx + 2] = float_to_u8(or).min(a_u8);
        self.buf[idx + 3] = a_u8;
    }

    fn fill_disc(&mut self, cx: f32, cy: f32, r: f32, col: Rgba) {
        if r <= 0.01 || col.a <= 0.002 {
            return;
        }
        let Some((x0, y0, x1, y1)) =
            clamp_bbox(self.w, self.h, cx - r - 2.0, cy - r - 2.0, cx + r + 2.0, cy + r + 2.0)
        else {
            return;
        };
        for y in y0..y1 {
            let fy = y as f32 + 0.5 - cy;
            for x in x0..x1 {
                let fx = x as f32 + 0.5 - cx;
                let d = (fx * fx + fy * fy).sqrt() - r;
                let cov = cov_from_sd(d);
                if cov > 0.0 {
                    self.blend_px(x, y, col, cov);
                }
            }
        }
    }

    fn fill_radial_glow(&mut self, cx: f32, cy: f32, r: f32, col: Rgba) {
        if r <= 0.1 || col.a <= 0.002 {
            return;
        }
        let Some((x0, y0, x1, y1)) =
            clamp_bbox(self.w, self.h, cx - r - 1.0, cy - r - 1.0, cx + r + 1.0, cy + r + 1.0)
        else {
            return;
        };
        let inv_r = 1.0 / r;
        for y in y0..y1 {
            let fy = y as f32 + 0.5 - cy;
            for x in x0..x1 {
                let fx = x as f32 + 0.5 - cx;
                let u = (fx * fx + fy * fy).sqrt() * inv_r;
                if u < 1.0 {
                    // Smooth bell falloff closely matching GDI+ PathGradientBrush
                    let fall = (1.0 - u) * (1.0 - u * 0.35);
                    self.blend_px(x, y, col, fall);
                }
            }
        }
    }

    fn fill_soft_ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, rot_rad: f32, col: Rgba) {
        if rx <= 0.5 || ry <= 0.5 || col.a <= 0.002 {
            return;
        }
        let reach = rx.max(ry) + 2.0;
        let Some((x0, y0, x1, y1)) =
            clamp_bbox(self.w, self.h, cx - reach, cy - reach, cx + reach, cy + reach)
        else {
            return;
        };
        let (sa, ca) = rot_rad.sin_cos();
        for y in y0..y1 {
            let dy = y as f32 + 0.5 - cy;
            for x in x0..x1 {
                let dx = x as f32 + 0.5 - cx;
                let (lx, ly) = rotate_pt(dx, dy, ca, -sa);
                let nx = lx / rx;
                let ny = ly / ry;
                let u = (nx * nx + ny * ny).sqrt();
                if u < 1.0 {
                    let fall = (1.0 - u) * (1.0 - u * 0.25);
                    self.blend_px(x, y, col, fall);
                }
            }
        }
    }

    fn fill_ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, rot_rad: f32, col: Rgba) {
        if rx <= 0.05 || ry <= 0.05 || col.a <= 0.002 {
            return;
        }
        let reach = rx.max(ry) + 2.5;
        let Some((x0, y0, x1, y1)) =
            clamp_bbox(self.w, self.h, cx - reach, cy - reach, cx + reach, cy + reach)
        else {
            return;
        };
        let (sa, ca) = rot_rad.sin_cos();
        for y in y0..y1 {
            let dy = y as f32 + 0.5 - cy;
            for x in x0..x1 {
                let dx = x as f32 + 0.5 - cx;
                let (lx, ly) = rotate_pt(dx, dy, ca, -sa);
                let sd = sd_ellipse_local(lx, ly, rx, ry);
                let cov = cov_from_sd(sd);
                if cov > 0.0 {
                    self.blend_px(x, y, col, cov);
                }
            }
        }
    }

    fn stroke_ellipse(
        &mut self,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        rot_rad: f32,
        width: f32,
        col: Rgba,
    ) {
        if rx <= 0.05 || ry <= 0.05 || width <= 0.05 || col.a <= 0.002 {
            return;
        }
        let hw = width * 0.5;
        let reach = rx.max(ry) + hw + 2.5;
        let Some((x0, y0, x1, y1)) =
            clamp_bbox(self.w, self.h, cx - reach, cy - reach, cx + reach, cy + reach)
        else {
            return;
        };
        let (sa, ca) = rot_rad.sin_cos();
        for y in y0..y1 {
            let dy = y as f32 + 0.5 - cy;
            for x in x0..x1 {
                let dx = x as f32 + 0.5 - cx;
                let (lx, ly) = rotate_pt(dx, dy, ca, -sa);
                let sd = sd_ellipse_local(lx, ly, rx, ry).abs() - hw;
                let cov = cov_from_sd(sd);
                if cov > 0.0 {
                    self.blend_px(x, y, col, cov);
                }
            }
        }
    }

    fn stroke_segment(&mut self, ax: f32, ay: f32, bx: f32, by: f32, width: f32, col: Rgba) {
        if width <= 0.05 || col.a <= 0.002 {
            return;
        }
        let hw = width * 0.5;
        let pad = hw + 2.0;
        let Some((x0, y0, x1, y1)) = clamp_bbox(
            self.w,
            self.h,
            ax.min(bx) - pad,
            ay.min(by) - pad,
            ax.max(bx) + pad,
            ay.max(by) + pad,
        ) else {
            return;
        };
        for y in y0..y1 {
            let py = y as f32 + 0.5;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let d = sd_segment(px, py, ax, ay, bx, by) - hw;
                let cov = cov_from_sd(d);
                if cov > 0.0 {
                    self.blend_px(x, y, col, cov);
                }
            }
        }
    }

    fn stroke_polyline(&mut self, pts: &[(f32, f32)], width: f32, closed: bool, col: Rgba) {
        if width <= 0.05 || col.a <= 0.002 || pts.len() < 2 {
            return;
        }
        let Some((min_x, min_y, max_x, max_y)) = poly_bounds(pts) else {
            return;
        };
        let hw = width * 0.5;
        let pad = hw + 2.0;
        let Some((x0, y0, x1, y1)) = clamp_bbox(
            self.w,
            self.h,
            min_x - pad,
            min_y - pad,
            max_x + pad,
            max_y + pad,
        ) else {
            return;
        };
        for y in y0..y1 {
            let py = y as f32 + 0.5;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let d = dist_to_polyline(px, py, pts, closed) - hw;
                let cov = cov_from_sd(d);
                if cov > 0.0 {
                    self.blend_px(x, y, col, cov);
                }
            }
        }
    }

    fn fill_polygon(&mut self, pts: &[(f32, f32)], col: Rgba) {
        if col.a <= 0.002 || pts.len() < 3 {
            return;
        }
        let Some((min_x, min_y, max_x, max_y)) = poly_bounds(pts) else {
            return;
        };
        let Some((x0, y0, x1, y1)) =
            clamp_bbox(self.w, self.h, min_x - 2.0, min_y - 2.0, max_x + 2.0, max_y + 2.0)
        else {
            return;
        };
        for y in y0..y1 {
            let py = y as f32 + 0.5;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let d = sd_polygon(px, py, pts);
                let cov = cov_from_sd(d);
                if cov > 0.0 {
                    self.blend_px(x, y, col, cov);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn fill_polygon_grad3<F>(
        &mut self,
        pts: &[(f32, f32)],
        c0: Rgba,
        c1: Rgba,
        c2: Rgba,
        mid_pos: f32,
        grad_t_fn: F,
    ) where
        F: Fn(f32, f32) -> f32,
    {
        if pts.len() < 3 {
            return;
        }
        let Some((min_x, min_y, max_x, max_y)) = poly_bounds(pts) else {
            return;
        };
        let Some((x0, y0, x1, y1)) =
            clamp_bbox(self.w, self.h, min_x - 2.0, min_y - 2.0, max_x + 2.0, max_y + 2.0)
        else {
            return;
        };
        let mp = mid_pos.clamp(0.05, 0.95);
        for y in y0..y1 {
            let py = y as f32 + 0.5;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let d = sd_polygon(px, py, pts);
                let cov = cov_from_sd(d);
                if cov > 0.0 {
                    let t = grad_t_fn(px, py).clamp(0.0, 1.0);
                    let col = if t < mp {
                        lerp_rgba(c0, c1, t / mp)
                    } else {
                        lerp_rgba(c1, c2, (t - mp) / (1.0 - mp))
                    };
                    self.blend_px(x, y, col, cov);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn stroke_arc(
        &mut self,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        start_rad: f32,
        sweep_rad: f32,
        width: f32,
        col: Rgba,
    ) {
        if rx <= 0.1 || ry <= 0.1 || width <= 0.05 || sweep_rad.abs() < 1.0e-3 {
            return;
        }
        let steps = ((sweep_rad.abs() * rx.max(ry)) * 0.45).ceil().clamp(6.0, 28.0) as usize;
        let mut pts = Vec::with_capacity(steps + 1);
        for i in 0..=steps {
            let a = start_rad + sweep_rad * (i as f32 / steps as f32);
            pts.push((cx + a.cos() * rx, cy + a.sin() * ry));
        }
        self.stroke_polyline(&pts, width, false, col);
    }

    fn stroke_cardinal_curve(
        &mut self,
        ctrl: &[(f32, f32)],
        tension: f32,
        width: f32,
        col: Rgba,
    ) {
        if ctrl.len() < 2 {
            return;
        }
        let mut pts = Vec::with_capacity((ctrl.len() - 1) * 8 + 1);
        pts.push(ctrl[0]);
        let n = ctrl.len();
        for i in 0..n - 1 {
            let p0 = if i == 0 { ctrl[0] } else { ctrl[i - 1] };
            let p1 = ctrl[i];
            let p2 = ctrl[i + 1];
            let p3 = if i + 2 < n { ctrl[i + 2] } else { ctrl[n - 1] };
            let m1x = tension * (p2.0 - p0.0);
            let m1y = tension * (p2.1 - p0.1);
            let m2x = tension * (p3.0 - p1.0);
            let m2y = tension * (p3.1 - p1.1);
            let c1 = (p1.0 + m1x / 3.0, p1.1 + m1y / 3.0);
            let c2 = (p2.0 - m2x / 3.0, p2.1 - m2y / 3.0);
            push_cubic_samples(&mut pts, p1, c1, c2, p2, 8);
        }
        self.stroke_polyline(&pts, width, false, col);
    }

    fn fill_spark_diamond(&mut self, cx: f32, cy: f32, r: f32, col: Rgba) {
        if r < 0.35 || col.a <= 0.005 {
            return;
        }
        let inner = r * 0.36;
        let tip = r * 1.35;
        let pts = [
            (cx, cy - tip),
            (cx + inner, cy - inner),
            (cx + tip, cy),
            (cx + inner, cy + inner),
            (cx, cy + tip),
            (cx - inner, cy + inner),
            (cx - tip, cy),
            (cx - inner, cy - inner),
        ];
        self.fill_polygon(&pts, col);
    }

    fn fill_star8(&mut self, cx: f32, cy: f32, outer_r: f32, inner_r: f32, rot_rad: f32, col: Rgba) {
        if outer_r < 0.4 || col.a <= 0.005 {
            return;
        }
        let mut pts = [(0.0f32, 0.0f32); 8];
        for (i, slot) in pts.iter_mut().enumerate() {
            let ang = rot_rad + i as f32 * (PI * 0.25);
            let rad = if i % 2 == 0 { outer_r } else { inner_r };
            *slot = (cx + ang.cos() * rad, cy + ang.sin() * rad);
        }
        self.fill_polygon(&pts, col);
    }

    fn fill_tiny_paw_print(&mut self, cx: f32, cy: f32, scale: f32, rot_deg: f32, alpha: f32) {
        if alpha <= 0.02 || scale <= 0.05 {
            return;
        }
        let u = scale * 0.85;
        let rot = rot_deg * (PI / 180.0);
        let (sa, ca) = rot.sin_cos();
        let tr = |lx: f32, ly: f32| {
            let (rx, ry) = rotate_pt(lx * u, ly * u, ca, sa);
            (cx + rx, cy + ry)
        };
        let rim = Rgba::from_u8(152, 178, 210, float_to_u8(alpha * (120.0 / 255.0)));
        let br = Rgba::from_u8(226, 238, 252, float_to_u8(alpha * (215.0 / 255.0)));

        let (sx, sy) = tr(0.0, 3.6);
        self.fill_ellipse(sx, sy, 5.8 * u, 3.8 * u, rot, rim);
        let (px, py) = tr(0.0, 2.4);
        self.fill_ellipse(px, py, 5.0 * u, 3.2 * u, rot, br);
        let toes = [(-4.6, -2.8), (-1.6, -5.0), (1.6, -5.0), (4.6, -2.8)];
        for (tx, ty) in toes {
            let (wx, wy) = tr(tx, ty);
            self.fill_ellipse(wx, wy, 1.6 * u, 1.8 * u, rot, br);
        }
    }

    /// Blits a premultiplied RGBA8 cat close-up bitmap centered and zoomed into this canvas,
    /// applying `cat_alpha`, `cat_offset_y`, `cat_scale`, and center rotation `cat_tilt_deg`,
    /// while preserving the strict premultiplied BGRA invariant (`b <= a && g <= a && r <= a`).
    #[allow(clippy::too_many_arguments)]
    fn blit_premul_rgba_closeup(
        &mut self,
        src_rgba: &[u8],
        src_w: u32,
        src_h: u32,
        shake_x: f32,
        shake_y: f32,
        cat_alpha: f32,
        cat_offset_y: f32,
        cat_scale: f32,
        cat_tilt_deg: f32,
    ) {
        let alpha_mul = cat_alpha.clamp(0.0, 1.0);
        if alpha_mul <= 0.01 {
            return;
        }
        let sw = src_w as usize;
        let sh = src_h as usize;
        let Some(need) = sw.checked_mul(sh).and_then(|px| px.checked_mul(4)) else {
            return;
        };
        if sw == 0 || sh == 0 || src_rgba.len() < need {
            return;
        }

        // Compute tight visible bounding box so transparent canvas margins don't shrink the close-up.
        let mut min_x = sw;
        let mut min_y = sh;
        let mut max_x = 0usize;
        let mut max_y = 0usize;
        for y in 0..sh {
            for x in 0..sw {
                let a = src_rgba[(y * sw + x) * 4 + 3];
                if a > 8 {
                    if x < min_x {
                        min_x = x;
                    }
                    if y < min_y {
                        min_y = y;
                    }
                    if x >= max_x {
                        max_x = x + 1;
                    }
                    if y >= max_y {
                        max_y = y + 1;
                    }
                }
            }
        }
        if min_x >= max_x || min_y >= max_y {
            return;
        }

        let crop_w = (max_x - min_x) as f32;
        let crop_h = (max_y - min_y) as f32;
        let target_w = self.w as f32 * 0.88;
        let target_h = self.h as f32 * 0.88;
        let base_scale = (target_w / crop_w).min(target_h / crop_h).max(0.01);
        let scale = (base_scale * cat_scale.clamp(0.1, 2.5)).max(0.01);
        let draw_w = crop_w * scale;
        let draw_h = crop_h * scale;
        let half_w = draw_w * 0.5;
        let half_h = draw_h * 0.5;

        let dst_cx = self.w as f32 * 0.5 + shake_x * 0.5;
        let dst_cy = self.h as f32 * 0.5 + cat_offset_y + shake_y * 0.5;
        let src_cx = min_x as f32 + crop_w * 0.5;
        let src_cy = min_y as f32 + crop_h * 0.5;

        let (sin_a, cos_a) = (cat_tilt_deg * (PI / 180.0)).sin_cos();
        let bound_hw = half_w * cos_a.abs() + half_h * sin_a.abs() + 1.0;
        let bound_hh = half_w * sin_a.abs() + half_h * cos_a.abs() + 1.0;

        let Some((x0, y0, x1, y1)) = clamp_bbox(
            self.w,
            self.h,
            dst_cx - bound_hw,
            dst_cy - bound_hh,
            dst_cx + bound_hw,
            dst_cy + bound_hh,
        ) else {
            return;
        };

        let inv_scale = 1.0 / scale;
        let max_sx = (sw - 1) as f32;
        let max_sy = (sh - 1) as f32;

        for y in y0..y1 {
            let dy = y as f32 + 0.5 - dst_cy;
            for x in x0..x1 {
                let dx = x as f32 + 0.5 - dst_cx;
                // Inverse rotation around close-up center
                let lx = dx * cos_a + dy * sin_a;
                let ly = -dx * sin_a + dy * cos_a;
                if lx.abs() > half_w || ly.abs() > half_h {
                    continue;
                }

                let sx = (src_cx + lx * inv_scale - 0.5).clamp(0.0, max_sx);
                let sy = (src_cy + ly * inv_scale - 0.5).clamp(0.0, max_sy);
                let sx0 = sx.floor() as usize;
                let sx1 = (sx0 + 1).min(sw - 1);
                let sy0 = sy.floor() as usize;
                let sy1 = (sy0 + 1).min(sh - 1);
                let wx = sx - sx0 as f32;
                let wx0 = 1.0 - wx;
                let wy = sy - sy0 as f32;
                let wy0 = 1.0 - wy;

                let i00 = (sy0 * sw + sx0) * 4;
                let i10 = (sy0 * sw + sx1) * 4;
                let i01 = (sy1 * sw + sx0) * 4;
                let i11 = (sy1 * sw + sx1) * 4;

                let w00 = wx0 * wy0;
                let w10 = wx * wy0;
                let w01 = wx0 * wy;
                let w11 = wx * wy;

                let raw_sa = (src_rgba[i00 + 3] as f32 * w00
                    + src_rgba[i10 + 3] as f32 * w10
                    + src_rgba[i01 + 3] as f32 * w01
                    + src_rgba[i11 + 3] as f32 * w11)
                    / 255.0;
                let sa = (raw_sa * alpha_mul).clamp(0.0, 1.0);
                if sa <= 1.0 / 512.0 {
                    continue;
                }
                let raw_sr = ((src_rgba[i00] as f32 * w00
                    + src_rgba[i10] as f32 * w10
                    + src_rgba[i01] as f32 * w01
                    + src_rgba[i11] as f32 * w11)
                    / 255.0)
                    .clamp(0.0, raw_sa);
                let raw_sg = ((src_rgba[i00 + 1] as f32 * w00
                    + src_rgba[i10 + 1] as f32 * w10
                    + src_rgba[i01 + 1] as f32 * w01
                    + src_rgba[i11 + 1] as f32 * w11)
                    / 255.0)
                    .clamp(0.0, raw_sa);
                let raw_sb = ((src_rgba[i00 + 2] as f32 * w00
                    + src_rgba[i10 + 2] as f32 * w10
                    + src_rgba[i01 + 2] as f32 * w01
                    + src_rgba[i11 + 2] as f32 * w11)
                    / 255.0)
                    .clamp(0.0, raw_sa);

                let sr = (raw_sr * alpha_mul).clamp(0.0, sa);
                let sg = (raw_sg * alpha_mul).clamp(0.0, sa);
                let sb = (raw_sb * alpha_mul).clamp(0.0, sa);

                let idx = (y * self.w + x) * 4;
                let db = self.buf[idx] as f32 / 255.0;
                let dg = self.buf[idx + 1] as f32 / 255.0;
                let dr = self.buf[idx + 2] as f32 / 255.0;
                let da = self.buf[idx + 3] as f32 / 255.0;

                let inv = 1.0 - sa;
                let oa = (sa + da * inv).clamp(0.0, 1.0);
                let or = (sr + dr * inv).clamp(0.0, oa);
                let og = (sg + dg * inv).clamp(0.0, oa);
                let ob = (sb + db * inv).clamp(0.0, oa);

                let a_u8 = float_to_u8(oa);
                self.buf[idx] = float_to_u8(ob).min(a_u8);
                self.buf[idx + 1] = float_to_u8(og).min(a_u8);
                self.buf[idx + 2] = float_to_u8(or).min(a_u8);
                self.buf[idx + 3] = a_u8;
            }
        }
    }
}

fn push_dirty(out: &mut Vec<DirtyRect>, w: u32, h: u32, x0: f32, y0: f32, x1: f32, y1: f32) {
    if !x0.is_finite() || !y0.is_finite() || !x1.is_finite() || !y1.is_finite() {
        return;
    }
    let ix0 = (x0.floor() as i32).clamp(0, w as i32) as u32;
    let iy0 = (y0.floor() as i32).clamp(0, h as i32) as u32;
    let ix1 = (x1.ceil() as i32).clamp(0, w as i32) as u32;
    let iy1 = (y1.ceil() as i32).clamp(0, h as i32) as u32;
    if ix1 > ix0 && iy1 > iy0 {
        out.push(DirtyRect {
            x0: ix0,
            y0: iy0,
            x1: ix1,
            y1: iy1,
        });
    }
}

// ============================================================================
// 1. TreatOverlay (160×160) — Creamy cat treat stick + squeezed puree tip
// ============================================================================

/// Pure visual parameters for rendering the floating creamy cat treat stick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TreatRenderParams {
    /// Lick consumption progress in `0.0..=1.0`.
    pub progress: f32,
    /// Animation clock in seconds (drives gentle bob, puree pulse, sparkle).
    pub time_sec: f32,
    /// Sleeve orientation in degrees (`42.0` matches v1 diagonal held pose).
    pub rot_deg: f32,
    /// Pop-out / fade scale multiplier.
    pub fade_scale: f32,
    /// Overall opacity in `0.0..=1.0`.
    pub fade_alpha: f32,
}

impl Default for TreatRenderParams {
    fn default() -> Self {
        Self {
            progress: 0.0,
            time_sec: 0.0,
            rot_deg: 42.0,
            fade_scale: 1.0,
            fade_alpha: 1.0,
        }
    }
}

impl TreatRenderParams {
    /// Sets the treat sleeve orientation from an angle in radians.
    #[inline]
    pub fn with_angle_rad(mut self, angle_rad: f32) -> Self {
        if angle_rad.is_finite() {
            self.rot_deg = angle_rad.to_degrees();
        }
        self
    }
}

/// Computes the exact screen-space puree squeeze tip position for a `TreatOverlay`
/// placed at `(win_x, win_y)`, directly reusing `cat_core::toys::treat_tip_position`.
#[inline]
pub fn treat_tip_position_screen(
    win_x: f32,
    win_y: f32,
    params: &TreatRenderParams,
) -> (f32, f32) {
    let origin = glam::Vec2::new(
        win_x + TREAT_CANVAS_W as f32 * 0.5,
        win_y + TREAT_CANVAS_H as f32 * 0.5,
    );
    let tip = cat_core::toys::treat_tip_position(
        origin,
        params.rot_deg.to_radians(),
        params.fade_scale,
        1.0 - params.progress.clamp(0.0, 1.0),
    );
    (tip.x, tip.y)
}

/// Computes the exact `TreatOverlay` window origin `(win_x, win_y)` so the rendered
/// puree squeeze tip lands 100% coincident with the cat's lick target `(tip_x, tip_y)`,
/// directly reusing `cat_core::toys::treat_tip_position`.
#[inline]
pub fn treat_window_origin_for_tip(
    tip_x: f32,
    tip_y: f32,
    params: &TreatRenderParams,
) -> (i32, i32) {
    let local_origin = glam::Vec2::new(
        TREAT_CANVAS_W as f32 * 0.5,
        TREAT_CANVAS_H as f32 * 0.5,
    );
    let local_tip = cat_core::toys::treat_tip_position(
        local_origin,
        params.rot_deg.to_radians(),
        params.fade_scale,
        1.0 - params.progress.clamp(0.0, 1.0),
    );
    (
        (tip_x - local_tip.x).round() as i32,
        (tip_y - local_tip.y).round() as i32,
    )
}

/// Pure pixel rasterizer for the creamy cat treat stick overlay (`TREAT_CANVAS_W × TREAT_CANVAS_H`).
/// Geometry matches `cat_core::toys::treat_tip_position` 1:1 so the rendered puree mouth
/// is 100% coincident with the cat's lick coordinate across all progress & rotation angles.
pub fn render_treat_overlay(buf: &mut [u8], w: usize, h: usize, params: &TreatRenderParams) {
    let Some(mut cv) = Canvas::new(buf, w, h) else {
        return;
    };
    cv.clear();
    let alpha = params.fade_alpha.clamp(0.0, 1.0);
    let fscale = params.fade_scale.max(0.0);
    if alpha <= 0.01 || fscale <= 0.05 {
        return;
    }

    let p = params.progress.clamp(0.0, 1.0);
    let bob = (params.time_sec * 5.2).sin() * 1.4;
    let rot = params.rot_deg * (PI / 180.0);
    let (sr, cr) = rot.sin_cos();

    // Exact 1:1 geometry shared with `cat_core::toys::treat_tip_position`.
    let art_scale = 1.35 * fscale;
    let full_len = 58.0f32;
    let tube_len = full_len * (1.0 - p * 0.76);
    let tube_w = 20.0f32;
    let half_w = tube_w * 0.5;
    let crimp_w = 7.0 + p * 6.0;

    let local_pivot_x = (tube_len + crimp_w * 0.4) * 0.36;
    let anchor_x = w as f32 * 0.5;
    let anchor_y = h as f32 * 0.5 + bob;

    let to_canvas = |lx: f32, ly: f32| -> (f32, f32) {
        let sx = (lx - local_pivot_x) * art_scale;
        let sy = ly * art_scale;
        let (rx, ry) = rotate_pt(sx, sy, cr, sr);
        (anchor_x + rx, anchor_y + ry)
    };
    let to_local = |cx: f32, cy: f32| -> (f32, f32) {
        let (rx, ry) = rotate_pt(cx - anchor_x, cy - anchor_y, cr, -sr);
        (rx / art_scale + local_pivot_x, ry / art_scale)
    };

    // 1. Soft warm drop shadow behind the sleeve
    {
        let sh_hx = (tube_len + 6.0) * 0.5;
        let sh_hy = half_w;
        let sh_cx = 2.0 + sh_hx;
        let sh_cy = 2.5;
        let sh_col = Rgba::from_u8(30, 20, 12, 48).with_alpha_mul(alpha);
        let reach = (sh_hx + sh_hy + 12.0) * art_scale;
        let (scx, scy) = to_canvas(sh_cx, sh_cy);
        if let Some((x0, y0, x1, y1)) =
            clamp_bbox(w, h, scx - reach, scy - reach, scx + reach, scy + reach)
        {
            for y in y0..y1 {
                for x in x0..x1 {
                    let (lx, ly) = to_local(x as f32 + 0.5, y as f32 + 0.5);
                    let sd = sd_rounded_box(lx - sh_cx, ly - sh_cy, sh_hx, sh_hy, 4.0) * art_scale;
                    let cov = cov_from_sd(sd - 0.8);
                    if cov > 0.0 {
                        cv.blend_px(x, y, sh_col, cov);
                    }
                }
            }
        }
    }

    // 2. Flattened crimped foil tail end (pleats show squeeze progress)
    {
        let cx_mid = tube_len - 2.0 + crimp_w * 0.5;
        let hx = crimp_w * 0.5;
        let hy = half_w - 1.5;
        let fill = Rgba::from_u8(242, 224, 198, 255).with_alpha_mul(alpha);
        let stroke = Rgba::from_u8(198, 134, 92, 255).with_alpha_mul(alpha);
        let (wc, wy) = to_canvas(cx_mid, 0.0);
        let reach = (hx + hy + 8.0) * art_scale;
        if let Some((x0, y0, x1, y1)) =
            clamp_bbox(w, h, wc - reach, wy - reach, wc + reach, wy + reach)
        {
            for y in y0..y1 {
                for x in x0..x1 {
                    let (lx, ly) = to_local(x as f32 + 0.5, y as f32 + 0.5);
                    let sd = sd_rounded_box(lx - cx_mid, ly, hx, hy, 2.0) * art_scale;
                    let fc = cov_from_sd(sd);
                    if fc > 0.0 {
                        cv.blend_px(x, y, fill, fc);
                    }
                    let sc = cov_from_sd(sd.abs() - 0.55 * art_scale);
                    if sc > 0.0 {
                        cv.blend_px(x, y, stroke, sc);
                    }
                }
            }
        }
        let pleats = if p > 0.45 { 3 } else { 2 };
        for i in 1..=pleats {
            let px = tube_len + crimp_w * (i as f32 / (pleats + 1) as f32);
            let a = to_canvas(px, -half_w + 2.5);
            let b = to_canvas(px, half_w - 2.5);
            cv.stroke_segment(a.0, a.1, b.0, b.1, 1.1 * art_scale, stroke);
        }
    }

    // 3. Warm cream body sleeve with coral-orange stripes, chevron band, gloss & brown outline
    {
        let hx = tube_len * 0.5;
        let hy = half_w;
        let body_top = Rgba::from_u8(255, 248, 232, 255).with_alpha_mul(alpha);
        let body_bot = Rgba::from_u8(250, 232, 202, 255).with_alpha_mul(alpha);
        let stripe_col = Rgba::from_u8(255, 127, 77, 255).with_alpha_mul(alpha);
        let band_col = Rgba::from_u8(255, 168, 120, 230).with_alpha_mul(alpha);
        let gloss_col = Rgba::from_u8(255, 255, 255, 118).with_alpha_mul(alpha);
        let outline_col = Rgba::from_u8(186, 108, 66, 255).with_alpha_mul(alpha);
        let (wc, wy) = to_canvas(hx, 0.0);
        let reach = (hx + hy + 8.0) * art_scale;

        if let Some((x0, y0, x1, y1)) =
            clamp_bbox(w, h, wc - reach, wy - reach, wc + reach, wy + reach)
        {
            for y in y0..y1 {
                for x in x0..x1 {
                    let (lx, ly) = to_local(x as f32 + 0.5, y as f32 + 0.5);
                    let sd = sd_rounded_box(lx - hx, ly, hx, hy, 3.5) * art_scale;
                    let body_cov = cov_from_sd(sd);
                    if body_cov > 0.0 {
                        let gt = ((ly + half_w) / tube_w).clamp(0.0, 1.0);
                        let mut col = lerp_rgba(body_top, body_bot, gt);

                        // Top & bottom coral-orange stripes clipped cleanly inside sleeve body
                        if (ly >= -half_w + 2.0 && ly <= -half_w + 6.2)
                            || (ly >= half_w - 6.2 && ly <= half_w - 2.0)
                        {
                            col = stripe_col;
                        }
                        // Decorative foil band when tube has room
                        if tube_len > 24.0 {
                            let band_x = tube_len * 0.42;
                            if lx >= band_x && lx <= band_x + 6.0 {
                                let bt = 230.0 / 255.0;
                                col.r = lerp(col.r, band_col.r, bt);
                                col.g = lerp(col.g, band_col.g, bt);
                                col.b = lerp(col.b, band_col.b, bt);
                            }
                        }
                        // Glossy upper highlight
                        if lx >= 2.0
                            && lx <= tube_len - 2.0
                            && ly >= -half_w + 1.2
                            && ly <= -half_w + 4.2
                        {
                            let gt_hi = 118.0 / 255.0;
                            col.r = lerp(col.r, gloss_col.r, gt_hi);
                            col.g = lerp(col.g, gloss_col.g, gt_hi);
                            col.b = lerp(col.b, gloss_col.b, gt_hi);
                        }
                        cv.blend_px(x, y, col, body_cov);
                    }
                    let out_cov = cov_from_sd(sd.abs() - 0.68 * art_scale);
                    if out_cov > 0.0 {
                        cv.blend_px(x, y, outline_col, out_cov);
                    }
                }
            }
        }
    }

    // 4. Creamy squeezed puree dollop peeking out of the open left tip
    // Exact center aligns 1:1 with `cat_core::toys::treat_tip_position`.
    let cream_scale = if p < 0.85 {
        1.0
    } else {
        (1.0 - (p - 0.85) / 0.15 * 0.75).max(0.25)
    };
    let cream_r = (6.8 + (params.time_sec * 9.0).sin() * 0.45) * cream_scale;
    let tip_center = cat_core::toys::treat_tip_position(
        glam::Vec2::new(anchor_x, anchor_y),
        rot,
        fscale,
        1.0 - p,
    );
    let c_sh = to_canvas(-cream_r * 0.15, 1.2);
    cv.fill_ellipse(
        c_sh.0,
        c_sh.1,
        cream_r * art_scale,
        cream_r * 0.78 * art_scale,
        rot,
        Rgba::from_u8(224, 184, 138, 140).with_alpha_mul(alpha),
    );
    let c_mid = (tip_center.x, tip_center.y);
    cv.fill_ellipse(
        c_mid.0,
        c_mid.1,
        cream_r * 0.975 * art_scale,
        cream_r * 0.82 * art_scale,
        rot,
        Rgba::from_u8(255, 241, 214, 255).with_alpha_mul(alpha),
    );
    cv.stroke_ellipse(
        c_mid.0,
        c_mid.1,
        cream_r * 0.975 * art_scale,
        cream_r * 0.82 * art_scale,
        rot,
        1.0 * art_scale,
        Rgba::from_u8(224, 182, 134, 220).with_alpha_mul(alpha),
    );
    let c_hi = to_canvas(-cream_r * 0.48, -cream_r * 0.33);
    cv.fill_ellipse(
        c_hi.0,
        c_hi.1,
        cream_r * 0.34 * art_scale,
        cream_r * 0.23 * art_scale,
        rot,
        Rgba::from_u8(255, 255, 255, 215).with_alpha_mul(alpha),
    );

    // 5. Warm golden sparkle near tip when actively being licked
    if p > 0.01 && p < 0.96 {
        let tw = 0.55 + 0.45 * (params.time_sec * 14.0).sin();
        let sp_c = to_canvas(-cream_r * 1.25, -cream_r * 0.95);
        let sp_col = Rgba::from_u8(255, 232, 148, float_to_u8(210.0 / 255.0 * tw))
            .with_alpha_mul(alpha);
        let sr_len = 3.2 * tw * art_scale;
        cv.stroke_segment(sp_c.0 - sr_len, sp_c.1, sp_c.0 + sr_len, sp_c.1, 1.4 * art_scale, sp_col);
        cv.stroke_segment(sp_c.0, sp_c.1 - sr_len, sp_c.0, sp_c.1 + sr_len, 1.4 * art_scale, sp_col);
    }
}

/// Floating `160×160` creamy cat treat stick window.
pub struct TreatOverlay {
    win: LayeredSpriteWindow,
}

impl TreatOverlay {
    pub fn new() -> windows::core::Result<Self> {
        Ok(Self {
            win: LayeredSpriteWindow::create(TREAT_CANVAS_W, TREAT_CANVAS_H)?,
        })
    }

    pub fn update(&mut self, win_x: i32, win_y: i32, params: &TreatRenderParams) -> windows::core::Result<()> {
        if params.fade_alpha <= 0.01 || params.fade_scale <= 0.05 {
            self.win.hide();
            return Ok(());
        }
        let (w, h) = self.win.size();
        if let Some(buf) = self.win.pixels_mut() {
            render_treat_overlay(buf, w as usize, h as usize, params);
        }
        self.win.present_at(win_x, win_y, 255)
    }

    /// Presents the treat overlay aligned so the squeezed puree tip lands exactly at `(tip_x, tip_y)`.
    pub fn update_at_tip(
        &mut self,
        tip_x: f32,
        tip_y: f32,
        params: &TreatRenderParams,
    ) -> windows::core::Result<()> {
        let (win_x, win_y) = treat_window_origin_for_tip(tip_x, tip_y, params);
        self.update(win_x, win_y, params)
    }

    pub fn hide(&mut self) {
        self.win.hide();
    }

    pub fn is_visible(&self) -> bool {
        self.win.is_visible()
    }

    pub fn hwnd(&self) -> HWND {
        self.win.hwnd()
    }
}

// ============================================================================
// 2. LaserOverlay (128×128) — 4-point trail + #FF1F3D core + white-hot center
// ============================================================================

/// Single tapering afterimage sample relative to the current laser dot center.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LaserTrailSample {
    pub dx: f32,
    pub dy: f32,
    pub age: f32,
}

/// Pure visual parameters for rendering the red laser dot overlay.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LaserRenderParams {
    /// Fixed-capacity 4-point trail ordered newest (`[0]`) to oldest.
    pub trail: [LaserTrailSample; LASER_MAX_TRAIL],
    pub trail_count: usize,
    /// Animation clock in seconds (drives subtle resting breathing pulse).
    pub time_sec: f32,
    /// Overall opacity in `0.0..=1.0` (`0.0` hides the window).
    pub alpha: f32,
}

/// Pure pixel rasterizer for the laser dot overlay (`LASER_CANVAS_W × LASER_CANVAS_H`).
pub fn render_laser_overlay(buf: &mut [u8], w: usize, h: usize, params: &LaserRenderParams) {
    let Some(mut cv) = Canvas::new(buf, w, h) else {
        return;
    };
    cv.clear();
    let alpha = params.alpha.clamp(0.0, 1.0);
    if alpha <= 0.005 {
        return;
    }

    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let count = params.trail_count.min(LASER_MAX_TRAIL);

    // 1. Short tapering crimson afterimage trail (oldest -> newest)
    for i in (0..count).rev() {
        let tp = params.trail[i];
        if tp.dx * tp.dx + tp.dy * tp.dy < 2.25 {
            continue;
        }
        let tx = cx + tp.dx;
        let ty = cy + tp.dy;
        if tx < 8.0 || tx > w as f32 - 8.0 || ty < 8.0 || ty > h as f32 - 8.0 {
            continue;
        }
        let age_fade = 1.0 - (tp.age / LASER_MAX_TRAIL_AGE);
        if age_fade <= 0.02 {
            continue;
        }
        let idx_fade = 1.0 - (i as f32 / (LASER_MAX_TRAIL + 1) as f32);
        let t = (age_fade * idx_fade).clamp(0.0, 1.0);
        let r_halo = 6.0 * (0.45 + 0.55 * t);
        let r_core = 3.2 * (0.42 + 0.58 * t);

        cv.fill_radial_glow(
            tx,
            ty,
            r_halo * 1.15,
            Rgba::from_u8(255, 31, 61, float_to_u8(78.0 / 255.0 * t)).with_alpha_mul(alpha),
        );
        cv.fill_disc(
            tx,
            ty,
            r_core,
            Rgba::from_u8(255, 58, 86, float_to_u8(145.0 / 255.0 * t)).with_alpha_mul(alpha),
        );
    }

    // Breathing pulse while resting on screen
    let pulse = 0.90 + 0.10 * (params.time_sec * 8.5).sin();
    let halo_r = 13.5 * pulse;
    let core_r = 4.5 * (0.94 + 0.06 * pulse);
    let hot_r = 2.2 * (0.95 + 0.05 * pulse);

    // 2. Soft radial crimson glow (~13px radius)
    cv.fill_radial_glow(cx, cy, halo_r, Rgba::from_u8(255, 31, 61, 178).with_alpha_mul(alpha));
    // 3. Vibrant crimson core (#FF1F3D)
    cv.fill_disc(cx, cy, core_r, Rgba::from_u8(255, 31, 61, 245).with_alpha_mul(alpha));
    // 4. White-hot center specular pinpoint
    cv.fill_disc(cx, cy, hot_r, Rgba::from_u8(255, 245, 246, 250).with_alpha_mul(alpha));
}

/// Floating `128×128` red laser dot window.
pub struct LaserOverlay {
    win: LayeredSpriteWindow,
}

impl LaserOverlay {
    pub fn new() -> windows::core::Result<Self> {
        Ok(Self {
            win: LayeredSpriteWindow::create(LASER_CANVAS_W, LASER_CANVAS_H)?,
        })
    }

    pub fn update_at(&mut self, dot_x: f32, dot_y: f32, params: &LaserRenderParams) -> windows::core::Result<()> {
        if params.alpha <= 0.005 {
            self.win.hide();
            return Ok(());
        }
        let (w, h) = self.win.size();
        if let Some(buf) = self.win.pixels_mut() {
            render_laser_overlay(buf, w as usize, h as usize, params);
        }
        let win_x = (dot_x - w as f32 * 0.5).round() as i32;
        let win_y = (dot_y - h as f32 * 0.5).round() as i32;
        self.win.present_at(win_x, win_y, 255)
    }

    pub fn hide(&mut self) {
        self.win.hide();
    }

    pub fn is_visible(&self) -> bool {
        self.win.is_visible()
    }

    pub fn hwnd(&self) -> HWND {
        self.win.hwnd()
    }
}

// ============================================================================
// 3. YarnOverlay (160×160) — Ground shadow + dual palette + spinning arcs + tail
// ============================================================================

/// Pure visual parameters for rendering the rolling vector yarn ball.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct YarnRenderParams {
    /// Ball scale (`0.50..=1.50`).
    pub scale: f32,
    /// Spin angle in radians driving cross-wrapped yarn strand arcs.
    pub angle_rad: f32,
    /// Height above floor in pixels (`0.0` = resting on floor).
    pub height_above_floor: f32,
    /// `0` = warm coral pink, `1` = cream blue (masked with `& 1`).
    pub color_variant: u8,
    /// 4 elastic tail node offsets relative to the ball center.
    pub tail_offsets: [(f32, f32); YARN_TAIL_NODES],
    pub tail_valid: bool,
    /// Fade opacity in `0.0..=1.0`.
    pub fade_alpha: f32,
}

impl Default for YarnRenderParams {
    fn default() -> Self {
        Self {
            scale: 0.78,
            angle_rad: 0.0,
            height_above_floor: 0.0,
            color_variant: 0,
            tail_offsets: [(-20.0, 6.0), (-27.0, 8.0), (-34.0, 9.0), (-41.0, 10.0)],
            tail_valid: true,
            fade_alpha: 1.0,
        }
    }
}

/// Computes the physical yarn ball radius matching v1 `YarnBallForm.GetBallRadius`.
#[inline]
pub fn yarn_ball_radius(scale: f32) -> f32 {
    17.5 * scale.clamp(0.50, 1.50)
}

/// Pure pixel rasterizer for the rolling yarn ball overlay (`YARN_CANVAS_W × YARN_CANVAS_H`).
pub fn render_yarn_overlay(buf: &mut [u8], w: usize, h: usize, params: &YarnRenderParams) {
    let Some(mut cv) = Canvas::new(buf, w, h) else {
        return;
    };
    cv.clear();
    let alpha = params.fade_alpha.clamp(0.0, 1.0);
    if alpha <= 0.005 {
        return;
    }

    let s = params.scale.clamp(0.50, 1.50);
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let r = yarn_ball_radius(s);

    // Palette: 0 = warm coral pink, 1 = cream blue
    let (base_light, base_mid, base_dark, strand_light, strand_dark, outline_col, tail_col) =
        if (params.color_variant & 1) == 0 {
            (
                Rgba::from_u8(255, 168, 170, 255),
                Rgba::from_u8(240, 114, 122, 255),
                Rgba::from_u8(190, 68, 82, 255),
                Rgba::from_u8(255, 214, 214, 190),
                Rgba::from_u8(156, 48, 62, 165),
                Rgba::from_u8(126, 40, 52, 235),
                Rgba::from_u8(232, 98, 108, 255),
            )
        } else {
            (
                Rgba::from_u8(188, 224, 248, 255),
                Rgba::from_u8(112, 170, 214, 255),
                Rgba::from_u8(68, 118, 166, 255),
                Rgba::from_u8(230, 246, 255, 195),
                Rgba::from_u8(48, 88, 134, 165),
                Rgba::from_u8(42, 74, 112, 235),
                Rgba::from_u8(98, 158, 204, 255),
            )
        };

    // 1. Soft height-decaying elliptical ground shadow
    let height = params.height_above_floor.max(0.0);
    let sh_factor = (1.0 - height / (260.0 * s)).max(0.0);
    if sh_factor > 0.04 {
        let sh_offset = (h as f32 * 0.5 - r * 0.45).min(r + height.min(26.0 * s));
        let sh_rx = r * (1.025 + (1.0 - sh_factor) * 0.375);
        let sh_ry = r * (0.29 + (1.0 - sh_factor) * 0.07);
        let sh_cy = cy + sh_offset - 2.0 * s;
        cv.fill_soft_ellipse(
            cx,
            sh_cy,
            sh_rx,
            sh_ry,
            0.0,
            Rgba::from_u8(42, 34, 38, float_to_u8(78.0 / 255.0 * sh_factor)).with_alpha_mul(alpha),
        );
    }

    // 2. Flexible 4-node trailing yarn tail behind the ball
    if params.tail_valid {
        let anchor_x = cx - (params.angle_rad * 0.35).cos() * r * 0.78;
        let anchor_y = cy + (params.angle_rad * 0.35).sin() * r * 0.38 + r * 0.25;
        let mut pts = [(0.0f32, 0.0f32); YARN_TAIL_NODES + 1];
        pts[0] = (anchor_x, anchor_y);
        for (i, off) in params.tail_offsets.iter().enumerate() {
            pts[i + 1] = (cx + off.0, cy + off.1);
        }
        cv.stroke_cardinal_curve(
            &pts,
            0.55,
            (3.6 * s).max(2.2),
            Rgba::from_u8(48, 36, 40, 72).with_alpha_mul(alpha),
        );
        cv.stroke_cardinal_curve(&pts, 0.55, (3.4 * s).max(2.0), outline_col.with_alpha_mul(alpha));
        cv.stroke_cardinal_curve(&pts, 0.55, (2.2 * s).max(1.3), tail_col.with_alpha_mul(alpha));

        // Fluffy tuft tip
        let tip = pts[YARN_TAIL_NODES];
        let tuft_r = (2.3 * s).max(1.6);
        cv.fill_disc(tip.0, tip.1, tuft_r, base_light.with_alpha_mul(alpha));
        cv.stroke_ellipse(
            tip.0,
            tip.1,
            tuft_r,
            tuft_r,
            0.0,
            (1.0 * s).max(0.8),
            outline_col.with_alpha_mul(alpha),
        );
    }

    // 3. Plump spherical body with upper-left studio key light
    let key_x = cx - r * 0.30;
    let key_y = cy - r * 0.32;
    let max_d = r * 1.42;
    if let Some((x0, y0, x1, y1)) =
        clamp_bbox(w, h, cx - r - 3.0, cy - r - 3.0, cx + r + 3.0, cy + r + 3.0)
    {
        for y in y0..y1 {
            let py = y as f32 + 0.5;
            let dy = py - cy;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let dx = px - cx;
                let sd = (dx * dx + dy * dy).sqrt() - r;
                let cov = cov_from_sd(sd);
                if cov > 0.0 {
                    let ldx = px - key_x;
                    let ldy = py - key_y;
                    let t = ((ldx * ldx + ldy * ldy).sqrt() / max_d).clamp(0.0, 1.0);
                    let shade = if t < 0.52 {
                        lerp_rgba(base_light, base_mid, t / 0.52)
                    } else {
                        lerp_rgba(base_mid, base_dark, (t - 0.52) / 0.48)
                    };
                    cv.blend_px(x, y, shade.with_alpha_mul(alpha), cov);
                }
            }
        }
    }

    // 4. Rotating cross-wrapped yarn strand arcs strictly clipped inside the sphere
    let group_degs = [0.0f32, 58.0, -54.0, 114.0];
    let offsets = [-r * 0.48, 0.0, r * 0.48];
    let dark_w = (1.75 * s).max(1.1);
    let light_w = (1.45 * s).max(0.95);
    let dark_c = strand_dark.with_alpha_mul(alpha);
    let light_c = strand_light.with_alpha_mul(alpha);

    let mut band_dark = Vec::with_capacity(14);
    let mut band_light = Vec::with_capacity(14);
    for deg in group_degs {
        let ang = params.angle_rad + deg * (PI / 180.0);
        let (sa, ca) = ang.sin_cos();
        let xform = |lx: f32, ly: f32| {
            let (rx, ry) = rotate_pt(lx, ly, ca, sa);
            (cx + rx, cy + ry)
        };
        for (idx, &oy) in offsets.iter().enumerate() {
            let arch = if idx == 1 { r * 0.34 } else { r * 0.26 };
            band_dark.clear();
            band_light.clear();
            let d0 = xform(-r * 1.15, oy + arch * 0.45);
            let d1 = xform(-r * 0.40, oy - arch);
            let d2 = xform(r * 0.40, oy - arch);
            let d3 = xform(r * 1.15, oy + arch * 0.45);
            band_dark.push(d0);
            push_cubic_samples(&mut band_dark, d0, d1, d2, d3, 12);

            let l0 = xform(-r * 1.12, oy + arch * 0.45 - 1.3 * s);
            let l1 = xform(-r * 0.40, oy - arch - 1.3 * s);
            let l2 = xform(r * 0.40, oy - arch - 1.3 * s);
            let l3 = xform(r * 1.12, oy + arch * 0.45 - 1.3 * s);
            band_light.push(l0);
            push_cubic_samples(&mut band_light, l0, l1, l2, l3, 12);

            // Clipped polyline strokes so strands never bleed outside ball contour.
            stroke_polyline_clipped_disc(&mut cv, cx, cy, r, &band_dark, dark_w, dark_c);
            stroke_polyline_clipped_disc(&mut cv, cx, cy, r, &band_light, light_w, light_c);
        }
    }

    // 5. Crisp soft specular highlight + rim dot + delicate outer contour
    cv.fill_ellipse(
        cx - r * 0.25,
        cy - r * 0.39,
        r * 0.31,
        r * 0.21,
        -0.35,
        Rgba::from_u8(255, 255, 255, 118).with_alpha_mul(alpha),
    );
    cv.fill_ellipse(
        cx - r * 0.31,
        cy - r * 0.40,
        r * 0.11,
        r * 0.08,
        -0.25,
        Rgba::from_u8(255, 255, 255, 170).with_alpha_mul(alpha),
    );
    cv.stroke_ellipse(
        cx,
        cy,
        r,
        r,
        0.0,
        (1.55 * s).max(1.2),
        outline_col.with_alpha_mul(alpha),
    );
}

fn stroke_polyline_clipped_disc(
    cv: &mut Canvas<'_>,
    cx: f32,
    cy: f32,
    clip_r: f32,
    pts: &[(f32, f32)],
    width: f32,
    col: Rgba,
) {
    if pts.len() < 2 || col.a <= 0.002 {
        return;
    }
    let hw = width * 0.5;
    let Some((x0, y0, x1, y1)) =
        clamp_bbox(cv.w, cv.h, cx - clip_r - 1.0, cy - clip_r - 1.0, cx + clip_r + 1.0, cy + clip_r + 1.0)
    else {
        return;
    };
    for y in y0..y1 {
        let py = y as f32 + 0.5;
        let dy = py - cy;
        for x in x0..x1 {
            let px = x as f32 + 0.5;
            let dx = px - cx;
            let clip_cov = cov_from_sd((dx * dx + dy * dy).sqrt() - clip_r);
            if clip_cov <= 0.0 {
                continue;
            }
            let d = dist_to_polyline(px, py, pts, false) - hw;
            let cov = cov_from_sd(d) * clip_cov;
            if cov > 0.0 {
                cv.blend_px(x, y, col, cov);
            }
        }
    }
}

/// Floating `160×160` rolling yarn ball window.
pub struct YarnOverlay {
    win: LayeredSpriteWindow,
}

impl YarnOverlay {
    pub fn new() -> windows::core::Result<Self> {
        Ok(Self {
            win: LayeredSpriteWindow::create(YARN_CANVAS_W, YARN_CANVAS_H)?,
        })
    }

    pub fn update_at(&mut self, ball_x: f32, ball_y: f32, params: &YarnRenderParams) -> windows::core::Result<()> {
        if params.fade_alpha <= 0.005 {
            self.win.hide();
            return Ok(());
        }
        let (w, h) = self.win.size();
        if let Some(buf) = self.win.pixels_mut() {
            render_yarn_overlay(buf, w as usize, h as usize, params);
        }
        let win_x = (ball_x - w as f32 * 0.5).round() as i32;
        let win_y = (ball_y - h as f32 * 0.5).round() as i32;
        self.win.present_at(win_x, win_y, 255)
    }

    pub fn hide(&mut self) {
        self.win.hide();
    }

    pub fn is_visible(&self) -> bool {
        self.win.is_visible()
    }

    pub fn hwnd(&self) -> HWND {
        self.win.hwnd()
    }
}

// ============================================================================
// 4. FishTugOverlay (220×140 default, grows up to 780×260 on wide split)
// ============================================================================

/// Single golden dried fish crumb offset relative to the overlay center.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FishCrumbSample {
    pub dx: f32,
    pub dy: f32,
    pub radius: f32,
    /// Normalized lifetime progress in `0.0..=1.0`.
    pub life_ratio: f32,
    pub alt_color: bool,
}

/// Tug-of-war visual mode: intact stretching fish or snapped head/tail halves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FishTugVisual {
    Whole {
        rot_deg: f32,
        stretch_x: f32,
        height_above_floor: f32,
        show_spark: bool,
    },
    SplitHalves {
        left_dx: f32,
        left_dy: f32,
        left_rot_deg: f32,
        right_dx: f32,
        right_dy: f32,
        right_rot_deg: f32,
        half_scale: f32,
    },
}

/// Pure visual parameters for rendering the golden dried fish tug-of-war overlay.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FishTugRenderParams {
    pub mode: FishTugVisual,
    pub scale: f32,
    pub alpha: f32,
    pub time_sec: f32,
    pub crumbs: [FishCrumbSample; FISH_MAX_CRUMBS],
    pub crumb_count: usize,
}

impl Default for FishTugRenderParams {
    fn default() -> Self {
        Self {
            mode: FishTugVisual::Whole {
                rot_deg: 0.0,
                stretch_x: 1.0,
                height_above_floor: 0.0,
                show_spark: false,
            },
            scale: 0.78,
            alpha: 1.0,
            time_sec: 0.0,
            crumbs: [FishCrumbSample::default(); FISH_MAX_CRUMBS],
            crumb_count: 0,
        }
    }
}

fn build_whole_fish_poly<F: Fn(f32, f32) -> (f32, f32)>(s: f32, xform: F) -> Vec<(f32, f32)> {
    let mut pts = Vec::with_capacity(40);
    let p0 = xform(-34.0 * s, 0.0);
    pts.push(p0);
    push_cubic_samples(
        &mut pts,
        p0,
        xform(-28.0 * s, -16.0 * s),
        xform(6.0 * s, -17.0 * s),
        xform(21.0 * s, -5.0 * s),
        8,
    );
    push_cubic_samples(
        &mut pts,
        xform(21.0 * s, -5.0 * s),
        xform(28.0 * s, -12.0 * s),
        xform(36.0 * s, -14.0 * s),
        xform(36.0 * s, -7.0 * s),
        5,
    );
    push_cubic_samples(
        &mut pts,
        xform(36.0 * s, -7.0 * s),
        xform(34.0 * s, -3.0 * s),
        xform(30.0 * s, -1.0 * s),
        xform(29.0 * s, 0.0),
        3,
    );
    push_cubic_samples(
        &mut pts,
        xform(29.0 * s, 0.0),
        xform(30.0 * s, 1.0 * s),
        xform(34.0 * s, 3.0 * s),
        xform(36.0 * s, 7.0 * s),
        3,
    );
    push_cubic_samples(
        &mut pts,
        xform(36.0 * s, 7.0 * s),
        xform(36.0 * s, 14.0 * s),
        xform(28.0 * s, 12.0 * s),
        xform(21.0 * s, 5.0 * s),
        5,
    );
    push_cubic_samples(
        &mut pts,
        xform(21.0 * s, 5.0 * s),
        xform(6.0 * s, 17.0 * s),
        xform(-28.0 * s, 16.0 * s),
        p0,
        8,
    );
    pts
}

fn draw_whole_fish(
    cv: &mut Canvas<'_>,
    cx: f32,
    cy: f32,
    scale: f32,
    rot_deg: f32,
    stretch_x: f32,
    alpha: f32,
) {
    let sx = stretch_x.clamp(0.85, 1.32);
    let sy = 1.0 / sx.sqrt();
    let rot = rot_deg * (PI / 180.0);
    let (sr, cr) = rot.sin_cos();
    let s = scale.clamp(0.50, 1.50) * 1.18;

    let xform = |lx: f32, ly: f32| {
        let (rx, ry) = rotate_pt(lx * sx, ly * sy, cr, sr);
        (cx + rx, cy + ry)
    };
    let inv_local_y = |px: f32, py: f32| {
        let (_, ry) = rotate_pt(px - cx, py - cy, cr, -sr);
        ry / sy
    };

    let dorsal = [
        xform(-8.0 * s, -11.0 * s),
        xform(-2.0 * s, -22.0 * s),
        xform(10.0 * s, -11.0 * s),
    ];
    let body = build_whole_fish_poly(s, xform);
    let out_w = (6.2 * s).max(3.0);
    let cream_outline = Rgba::from_u8(255, 250, 238, 248).with_alpha_mul(alpha);

    cv.stroke_polyline(&dorsal, out_w, true, cream_outline);
    cv.stroke_polyline(&body, out_w, true, cream_outline);

    // Dorsal amber fin
    cv.fill_polygon_grad3(
        &dorsal,
        Rgba::from_u8(255, 206, 78, 255).with_alpha_mul(alpha),
        Rgba::from_u8(236, 168, 46, 255).with_alpha_mul(alpha),
        Rgba::from_u8(214, 128, 22, 255).with_alpha_mul(alpha),
        0.5,
        |px, py| ((inv_local_y(px, py) + 22.0 * s) / (12.0 * s)).clamp(0.0, 1.0),
    );

    // Roasted golden-amber 3-stop body gradient
    cv.fill_polygon_grad3(
        &body,
        Rgba::from_u8(255, 235, 146, 255).with_alpha_mul(alpha),
        Rgba::from_u8(248, 184, 52, 255).with_alpha_mul(alpha),
        Rgba::from_u8(198, 108, 16, 255).with_alpha_mul(alpha),
        0.56,
        |px, py| ((inv_local_y(px, py) + 18.0 * s) / (36.0 * s)).clamp(0.0, 1.0),
    );

    // Inner amber rim
    let rim_col = Rgba::from_u8(156, 82, 12, 210).with_alpha_mul(alpha);
    cv.stroke_polyline(&body, (1.5 * s).max(1.0), true, rim_col);

    // Glossy top specular strip
    let hi = xform(-6.0 * s, -7.9 * s);
    cv.fill_ellipse(
        hi.0,
        hi.1,
        16.0 * s * sx,
        2.6 * s * sy,
        rot,
        Rgba::from_u8(255, 252, 230, 145).with_alpha_mul(alpha),
    );

    // Gill curve & subtle golden scale arcs
    let gill_col = Rgba::from_u8(162, 88, 14, 175).with_alpha_mul(alpha);
    let gill_w = (1.6 * s).max(1.0);
    for (ax, ay, rx, ry, sw) in [
        (-16.5 * s, 0.0, 5.5 * s, 9.0 * s, 136.0f32),
        (-2.0 * s, 0.0, 4.0 * s, 6.0 * s, 124.0),
        (7.0 * s, 0.0, 4.0 * s, 5.5 * s, 124.0),
    ] {
        let half = sw * 0.5 * (PI / 180.0);
        let mut arc = Vec::with_capacity(9);
        for i in 0..=8 {
            let a = -half + (half * 2.0) * (i as f32 / 8.0);
            arc.push(xform(ax + a.cos() * rx, ay + a.sin() * ry));
        }
        cv.stroke_polyline(&arc, gill_w, false, gill_col);
    }

    // Side pectoral fin
    let fin = xform(-4.5 * s, 5.0 * s);
    cv.fill_ellipse(
        fin.0,
        fin.1,
        5.5 * s * sx,
        3.0 * s * sy,
        rot,
        Rgba::from_u8(236, 152, 34, 220).with_alpha_mul(alpha),
    );

    // Cute round fish eye (left head)
    let eye = xform(-21.5 * s, -3.0 * s);
    let er = 3.4 * s * (sx * sy).sqrt();
    cv.fill_disc(eye.0, eye.1, er, Rgba::from_u8(255, 252, 245, 255).with_alpha_mul(alpha));
    cv.fill_disc(eye.0, eye.1, er * 0.62, Rgba::from_u8(62, 38, 18, 255).with_alpha_mul(alpha));
    let glint = xform(-21.5 * s - 0.55 * s, -3.0 * s - 0.85 * s);
    cv.fill_disc(glint.0, glint.1, er * 0.24, Rgba::from_u8(255, 255, 255, 255).with_alpha_mul(alpha));

    // Tail fin lines
    let t_col = Rgba::from_u8(162, 88, 14, 140).with_alpha_mul(alpha);
    let t_w = (1.2 * s).max(0.9);
    let ta1 = xform(22.0 * s, -2.0 * s);
    let tb1 = xform(32.0 * s, -7.0 * s);
    let ta2 = xform(22.0 * s, 2.0 * s);
    let tb2 = xform(32.0 * s, 7.0 * s);
    cv.stroke_segment(ta1.0, ta1.1, tb1.0, tb1.1, t_w, t_col);
    cv.stroke_segment(ta2.0, ta2.1, tb2.0, tb2.1, t_w, t_col);
}

fn draw_fish_half(
    cv: &mut Canvas<'_>,
    cx: f32,
    cy: f32,
    scale: f32,
    rot_deg: f32,
    alpha: f32,
    is_head_half: bool,
) {
    let rot = rot_deg * (PI / 180.0);
    let (sr, cr) = rot.sin_cos();
    let s = scale.max(0.05) * 1.15;
    let xform = |lx: f32, ly: f32| {
        let (rx, ry) = rotate_pt(lx, ly, cr, sr);
        (cx + rx, cy + ry)
    };
    let inv_local_y = |px: f32, py: f32| {
        let (_, ry) = rotate_pt(px - cx, py - cy, cr, -sr);
        ry
    };

    let mut pts = Vec::with_capacity(28);
    if is_head_half {
        let p0 = xform(-24.0 * s, 0.0);
        pts.push(p0);
        push_cubic_samples(
            &mut pts,
            p0,
            xform(-18.0 * s, -15.0 * s),
            xform(4.0 * s, -15.0 * s),
            xform(10.0 * s, -12.0 * s),
            6,
        );
        pts.push(xform(13.0 * s, -5.0 * s));
        pts.push(xform(8.0 * s, 0.0));
        pts.push(xform(14.0 * s, 6.0 * s));
        pts.push(xform(9.0 * s, 12.0 * s));
        push_cubic_samples(
            &mut pts,
            xform(9.0 * s, 12.0 * s),
            xform(-18.0 * s, 15.0 * s),
            xform(-24.0 * s, 4.0 * s),
            p0,
            6,
        );
    } else {
        let p0 = xform(-12.0 * s, -11.0 * s);
        pts.push(p0);
        pts.push(xform(-8.0 * s, -5.0 * s));
        pts.push(xform(-13.0 * s, 0.0));
        pts.push(xform(-7.0 * s, 6.0 * s));
        pts.push(xform(-11.0 * s, 11.0 * s));
        push_cubic_samples(
            &mut pts,
            xform(-11.0 * s, 11.0 * s),
            xform(-2.0 * s, 13.0 * s),
            xform(6.0 * s, 10.0 * s),
            xform(12.0 * s, 5.0 * s),
            4,
        );
        push_cubic_samples(
            &mut pts,
            xform(12.0 * s, 5.0 * s),
            xform(18.0 * s, 12.0 * s),
            xform(26.0 * s, 13.0 * s),
            xform(25.0 * s, 6.0 * s),
            4,
        );
        pts.push(xform(20.0 * s, 0.0));
        pts.push(xform(25.0 * s, -6.0 * s));
        push_cubic_samples(
            &mut pts,
            xform(25.0 * s, -6.0 * s),
            xform(26.0 * s, -13.0 * s),
            xform(18.0 * s, -12.0 * s),
            xform(12.0 * s, -5.0 * s),
            4,
        );
        push_cubic_samples(
            &mut pts,
            xform(12.0 * s, -5.0 * s),
            xform(6.0 * s, -10.0 * s),
            xform(-2.0 * s, -13.0 * s),
            p0,
            4,
        );
    }

    let out_w = (5.4 * s).max(2.8);
    cv.stroke_polyline(&pts, out_w, true, Rgba::from_u8(255, 250, 238, 246).with_alpha_mul(alpha));
    cv.fill_polygon_grad3(
        &pts,
        Rgba::from_u8(255, 232, 132, 255).with_alpha_mul(alpha),
        Rgba::from_u8(240, 174, 48, 255).with_alpha_mul(alpha),
        Rgba::from_u8(204, 114, 18, 255).with_alpha_mul(alpha),
        0.52,
        |px, py| ((inv_local_y(px, py) + 15.0 * s) / (30.0 * s)).clamp(0.0, 1.0),
    );
    cv.stroke_polyline(&pts, (1.4 * s).max(0.9), true, Rgba::from_u8(156, 82, 12, 205).with_alpha_mul(alpha));

    // Pale warm fish meat along torn edge
    let meat_col = Rgba::from_u8(255, 240, 198, 225).with_alpha_mul(alpha);
    let meat_w = (2.6 * s).max(1.4);
    if is_head_half {
        let a = xform(9.0 * s, -8.0 * s);
        let b = xform(8.0 * s, 8.0 * s);
        cv.stroke_segment(a.0, a.1, b.0, b.1, meat_w, meat_col);

        let eye = xform(-12.5 * s, -2.5 * s);
        let er = 3.0 * s;
        cv.fill_disc(eye.0, eye.1, er, Rgba::from_u8(255, 252, 245, 255).with_alpha_mul(alpha));
        cv.fill_disc(eye.0, eye.1, er * 0.60, Rgba::from_u8(62, 38, 18, 255).with_alpha_mul(alpha));
    } else {
        let a = xform(-9.0 * s, -8.0 * s);
        let b = xform(-9.0 * s, 8.0 * s);
        cv.stroke_segment(a.0, a.1, b.0, b.1, meat_w, meat_col);
    }
}

/// Pure pixel rasterizer for the golden dried fish tug-of-war overlay.
pub fn render_fish_tug_overlay(buf: &mut [u8], w: usize, h: usize, params: &FishTugRenderParams) {
    let Some(mut cv) = Canvas::new(buf, w, h) else {
        return;
    };
    cv.clear();
    let alpha = params.alpha.clamp(0.0, 1.0);
    let s = params.scale.clamp(0.50, 1.50);
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;

    if alpha > 0.01 {
        match params.mode {
            FishTugVisual::Whole {
                rot_deg,
                stretch_x,
                height_above_floor,
                show_spark,
            } => {
                // Soft elliptical drop shadow grounded below fish
                let h_above = height_above_floor.max(0.0);
                let sh_scale = (1.0 - h_above / (240.0 * s)).clamp(0.35, 1.0);
                let sh_rx = 36.0 * s * sh_scale;
                let sh_ry = 7.5 * s * sh_scale;
                let sh_y = (cy + 26.0 * s + h_above.min(24.0 * s)).min(h as f32 - 8.0);
                cv.fill_soft_ellipse(
                    cx,
                    sh_y,
                    sh_rx,
                    sh_ry,
                    0.0,
                    Rgba::from_u8(60, 42, 20, float_to_u8(72.0 / 255.0 * sh_scale))
                        .with_alpha_mul(alpha),
                );

                draw_whole_fish(&mut cv, cx, cy, s, rot_deg, stretch_x, alpha);

                if show_spark {
                    let pulse = 0.65 + 0.35 * (params.time_sec * 28.0).sin();
                    let sr = (5.0 + 2.8 * pulse) * s;
                    cv.fill_star8(
                        cx,
                        cy - 3.0 * s,
                        sr,
                        sr * 0.30,
                        params.time_sec * 3.5,
                        Rgba::from_u8(255, 248, 200, float_to_u8(235.0 / 255.0 * pulse))
                            .with_alpha_mul(alpha),
                    );
                }
            }
            FishTugVisual::SplitHalves {
                left_dx,
                left_dy,
                left_rot_deg,
                right_dx,
                right_dy,
                right_rot_deg,
                half_scale,
            } => {
                let hs = half_scale.clamp(0.05, 1.25);
                draw_fish_half(&mut cv, cx + left_dx, cy + left_dy, s * hs, left_rot_deg, alpha, true);
                draw_fish_half(&mut cv, cx + right_dx, cy + right_dy, s * hs, right_rot_deg, alpha, false);
            }
        }
    }

    // Golden flying crumb particles
    let c_count = params.crumb_count.min(FISH_MAX_CRUMBS);
    for c in params.crumbs.iter().take(c_count) {
        let u = c.life_ratio.clamp(0.0, 1.0);
        let ca = (1.0 - u) * alpha;
        if ca <= 0.02 {
            continue;
        }
        let lx = cx + c.dx;
        let ly = cy + c.dy;
        let r = c.radius.max(0.4) * (1.0 - u * 0.4);
        let col = if c.alt_color {
            Rgba::from_u8(245, 168, 52, float_to_u8(225.0 / 255.0 * ca))
        } else {
            Rgba::from_u8(255, 224, 126, float_to_u8(235.0 / 255.0 * ca))
        };
        cv.fill_disc(lx, ly, r, col);
    }
}

/// Floating golden dried fish tug-of-war window (grow-only DIB up to `780×260`).
pub struct FishTugOverlay {
    win: LayeredSpriteWindow,
}

impl FishTugOverlay {
    pub fn new() -> windows::core::Result<Self> {
        Ok(Self {
            win: LayeredSpriteWindow::create(FISH_TUG_DEFAULT_W, FISH_TUG_DEFAULT_H)?,
        })
    }

    pub fn update(
        &mut self,
        center_x: f32,
        center_y: f32,
        req_w: u32,
        req_h: u32,
        params: &FishTugRenderParams,
    ) -> windows::core::Result<()> {
        if params.alpha <= 0.01 && params.crumb_count == 0 {
            self.win.hide();
            return Ok(());
        }
        let (cur_w, cur_h) = self.win.size();
        let target_w = req_w.clamp(FISH_TUG_DEFAULT_W, FISH_TUG_MAX_W).max(cur_w);
        let target_h = req_h.clamp(FISH_TUG_DEFAULT_H, FISH_TUG_MAX_H).max(cur_h);
        let mut w = (target_w + 1) & !1;
        let mut h = (target_h + 1) & !1;
        if w > FISH_TUG_MAX_W {
            w = FISH_TUG_MAX_W;
        }
        if h > FISH_TUG_MAX_H {
            h = FISH_TUG_MAX_H;
        }
        self.win.ensure_size(w, h)?;
        if let Some(buf) = self.win.pixels_mut() {
            render_fish_tug_overlay(buf, w as usize, h as usize, params);
        }
        let win_x = (center_x - w as f32 * 0.5).round() as i32;
        let win_y = (center_y - h as f32 * 0.5).round() as i32;
        self.win.present_at(win_x, win_y, 255)
    }

    pub fn hide(&mut self) {
        self.win.hide();
    }

    pub fn is_visible(&self) -> bool {
        self.win.is_visible()
    }

    pub fn hwnd(&self) -> HWND {
        self.win.hwnd()
    }
}

// ============================================================================
// 5. ScreenGlassOverlay (420×360) — Warm breath fog + 2 rosy plum-blossom paws
// ============================================================================

/// Single rosy plum-blossom paw print pressed on the fogged glass.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct GlassPawPrint {
    pub dx: f32,
    pub dy: f32,
    pub scale: f32,
    pub rot_deg: f32,
    pub alpha: f32,
    pub press_pop: f32,
    /// Brief fluffy paw-back cuff opacity during initial slap (`0.0` = hidden).
    pub cuff_alpha: f32,
}

/// Pure visual parameters for the `420×360` screen-glass mist & paw-print overlay.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenGlassRenderParams<'a> {
    pub fog_alpha: f32,
    pub fog_spread: f32,
    pub shake_x: f32,
    pub shake_y: f32,
    pub paw_prints: [GlassPawPrint; 2],
    /// Uses darker fur tint for the transient paw-back cuff when pressing.
    pub dark_fur_cuff: bool,
    /// Optional close-up premultiplied RGBA8 bitmap of the active cat (live skin + accessory),
    /// composited centered & enlarged underneath the breath fog and plum-blossom paw prints.
    pub cat_rgba: Option<&'a [u8]>,
    pub cat_w: u32,
    pub cat_h: u32,
    /// Close-up cat opacity (`<= 0.01` skips drawing the cat face completely so no double-cat ghost appears).
    pub cat_alpha: f32,
    /// Vertical slide offset in pixels (positive slides down off the glass).
    pub cat_offset_y: f32,
    /// Relative close-up scale multiplier (`1.0` = full pop-in size).
    pub cat_scale: f32,
    /// Center tilt angle in degrees during shy slide-off.
    pub cat_tilt_deg: f32,
}

impl<'a> Default for ScreenGlassRenderParams<'a> {
    fn default() -> Self {
        let mut p = Self::from_elapsed(1.25);
        p.cat_alpha = 1.0;
        p.cat_offset_y = 0.0;
        p.cat_scale = 1.0;
        p.cat_tilt_deg = 0.0;
        p
    }
}

impl<'a> ScreenGlassRenderParams<'a> {
    /// Generates exact animated fog, micro-shake, cat close-up transforms, and 2 staggered
    /// rosy plum-blossom paw prints from elapsed seconds in `0.0..=GLASS_TOTAL_DURATION`.
    pub fn from_elapsed(elapsed_sec: f32) -> Self {
        let t = elapsed_sec.max(0.0);
        if t >= GLASS_TOTAL_DURATION {
            return Self {
                fog_alpha: 0.0,
                fog_spread: 1.0,
                shake_x: 0.0,
                shake_y: 0.0,
                paw_prints: [GlassPawPrint::default(); 2],
                dark_fur_cuff: false,
                cat_rgba: None,
                cat_w: 0,
                cat_h: 0,
                cat_alpha: 0.0,
                cat_offset_y: 0.0,
                cat_scale: 1.0,
                cat_tilt_deg: 0.0,
            };
        }

        // Stage-aligned cat close-up pop-in, breathe, and slide-down fade-out (0.0 after 2.28s)
        const GLASS_BEAT2_END: f32 = 1.65;
        let (cat_alpha, cat_offset_y, cat_scale, cat_tilt_deg) = if t < GLASS_BEAT1_END {
            let u = (t / GLASS_BEAT1_END).clamp(0.0, 1.0);
            let e_out = 1.0 - (1.0 - u) * (1.0 - u);
            (
                0.35 + 0.65 * (u * 1.4).min(1.0),
                (1.0 - e_out) * 52.0,
                0.56 + 0.44 * e_out,
                0.0,
            )
        } else if t < GLASS_BEAT2_END {
            let bt = t - GLASS_BEAT1_END;
            (1.0, (bt * 2.1).sin() * 1.6, 1.0 + 0.016 * (bt * 4.2).sin(), 0.0)
        } else if t < GLASS_CAT_SLIDE_END {
            let u = ((t - GLASS_BEAT2_END) / (GLASS_CAT_SLIDE_END - GLASS_BEAT2_END)).clamp(0.0, 1.0);
            let e_in = u * u * (2.2 - 1.2 * u);
            (
                1.0 - ((u - 0.25) / 0.75).clamp(0.0, 1.0),
                e_in * 340.0 * 0.56,
                1.0 - 0.14 * e_in,
                -6.5 * e_in,
            )
        } else {
            (0.0, 0.0, 1.0, 0.0)
        };

        // Subtle elastic glass slap shake at each paw impact
        let mut shake_x = 0.0f32;
        let mut shake_y = 0.0f32;
        for impact in [GLASS_PAW_STAMP_1_TIME, GLASS_PAW_STAMP_2_TIME] {
            if t >= impact && t < impact + 0.14 {
                let sp = (t - impact) / 0.14;
                let decay = (1.0 - sp) * (1.0 - sp);
                shake_x += (sp * PI * 5.0).sin() * 3.8 * decay;
                shake_y += (sp * PI * 4.0).cos() * 3.2 * decay;
            }
        }

        // Warm milky breath fog exhale -> gentle breathing -> soft evaporate
        let (fog_alpha, fog_spread) = if t < GLASS_BEAT1_END {
            (0.0, 0.52)
        } else if t < 0.72 {
            let u = ((t - GLASS_BEAT1_END) / 0.42).clamp(0.0, 1.0);
            let a = 1.0 - (1.0 - u) * (1.0 - u);
            (a, 0.52 + 0.48 * a)
        } else if t < GLASS_CAT_SLIDE_END {
            let pulse = 0.88 + 0.12 * ((t - 0.72) * 3.8).sin();
            let spread = 1.0 + 0.08 * ((t - 0.72) * 2.4).sin();
            (pulse, spread)
        } else {
            let u = ((t - GLASS_CAT_SLIDE_END) / (GLASS_TOTAL_DURATION - GLASS_CAT_SLIDE_END))
                .clamp(0.0, 1.0);
            (0.88 * (1.0 - u) * (1.0 - u * 0.35), 1.04 + 0.14 * u)
        };

        let eval_paw = |stamp_t: f32, dx: f32, dy: f32, scale: f32, rot_deg: f32| -> GlassPawPrint {
            if t < stamp_t {
                return GlassPawPrint::default();
            }
            let pt = t - stamp_t;
            let alpha = if pt < 0.06 {
                pt / 0.06
            } else if t < GLASS_CAT_SLIDE_END {
                0.94
            } else {
                let u = ((t - GLASS_CAT_SLIDE_END) / (GLASS_TOTAL_DURATION - GLASS_CAT_SLIDE_END))
                    .clamp(0.0, 1.0);
                0.94 * (1.0 - u) * (1.0 - u * 0.40)
            };
            let press_pop = if pt < 0.08 {
                0.86 + 0.14 * ease_out_back(pt / 0.08)
            } else {
                1.0
            };
            let cuff_alpha = if pt < 0.80 {
                let fade = if pt < 0.47 {
                    1.0
                } else {
                    (1.0 - (pt - 0.47) / 0.33).clamp(0.0, 1.0)
                };
                fade * 0.85
            } else {
                0.0
            };
            GlassPawPrint {
                dx,
                dy,
                scale,
                rot_deg,
                alpha,
                press_pop,
                cuff_alpha,
            }
        };

        let paw1 = eval_paw(GLASS_PAW_STAMP_1_TIME, -56.0, 20.0, 1.02, -16.0);
        let paw2 = eval_paw(GLASS_PAW_STAMP_2_TIME, 62.0, -6.0, 0.94, 14.0);

        Self {
            fog_alpha,
            fog_spread,
            shake_x,
            shake_y,
            paw_prints: [paw1, paw2],
            dark_fur_cuff: false,
            cat_rgba: None,
            cat_w: 0,
            cat_h: 0,
            cat_alpha,
            cat_offset_y,
            cat_scale,
            cat_tilt_deg,
        }
    }
}

fn draw_plum_blossom_paw(
    cv: &mut Canvas<'_>,
    cx: f32,
    cy: f32,
    unit: f32,
    rot_deg: f32,
    alpha: f32,
) {
    if alpha <= 0.015 || unit <= 0.05 {
        return;
    }
    let rot = rot_deg * (PI / 180.0);
    let (sa, ca) = rot.sin_cos();
    let tr = |lx: f32, ly: f32| {
        let (rx, ry) = rotate_pt(lx * unit, ly * unit, ca, sa);
        (cx + rx, cy + ry)
    };

    // Soft foggy halo pressed into steamed glass
    cv.fill_soft_ellipse(
        cx,
        cy - 1.0 * unit,
        42.0 * unit,
        39.0 * unit,
        rot,
        Rgba::from_u8(255, 232, 238, float_to_u8(92.0 / 255.0 * alpha)),
    );

    let pad_out = Rgba::from_u8(248, 174, 194, float_to_u8(122.0 / 255.0 * alpha));
    let pad_core = Rgba::from_u8(244, 142, 168, float_to_u8(228.0 / 255.0 * alpha));
    let pad_hi = Rgba::from_u8(255, 212, 224, float_to_u8(155.0 / 255.0 * alpha));

    // Main rounded palm pad
    let pc = tr(0.0, 8.25);
    cv.fill_ellipse(pc.0, pc.1, 19.5 * unit, 13.75 * unit, rot, pad_out);
    cv.fill_ellipse(pc.0, pc.1, 17.5 * unit, 11.75 * unit, rot, pad_core);
    let ph = tr(-4.0, 4.75);
    cv.fill_ellipse(ph.0, ph.1, 6.5 * unit, 3.25 * unit, rot, pad_hi);

    // 4 arched rosy plum-blossom toe beans
    let toes = [
        (-20.5f32, -8.5f32, -26.0f32, 6.2f32, 8.0f32),
        (-7.8, -19.5, -9.0, 6.8, 8.8),
        (7.8, -19.5, 9.0, 6.8, 8.8),
        (20.5, -8.5, 26.0, 6.2, 8.0),
    ];
    for (tx, ty, tr_deg, rx, ry) in toes {
        let wc = tr(tx, ty);
        let toe_rot = rot + tr_deg * (PI / 180.0);
        cv.fill_ellipse(wc.0, wc.1, (rx + 1.8) * unit, (ry + 1.8) * unit, toe_rot, pad_out);
        cv.fill_ellipse(wc.0, wc.1, rx * unit, ry * unit, toe_rot, pad_core);
        let (htx, hty) = rotate_pt(-rx * 0.16 * unit, -ry * 0.30 * unit, toe_rot.cos(), toe_rot.sin());
        cv.fill_ellipse(wc.0 + htx, wc.1 + hty, rx * 0.36 * unit, ry * 0.26 * unit, toe_rot, pad_hi);
    }
}

fn draw_fluffy_paw_cuff(
    cv: &mut Canvas<'_>,
    cx: f32,
    cy: f32,
    unit: f32,
    rot_deg: f32,
    alpha: f32,
    dark_fur: bool,
) {
    if alpha <= 0.015 || unit <= 0.05 {
        return;
    }
    let rot = rot_deg * (PI / 180.0);
    let (sa, ca) = rot.sin_cos();
    let tr = |lx: f32, ly: f32| {
        let (rx, ry) = rotate_pt(lx * unit, ly * unit, ca, sa);
        (cx + rx, cy + ry)
    };
    let rim = Rgba::from_u8(255, 255, 255, float_to_u8(230.0 / 255.0 * alpha));
    let fur = if dark_fur {
        Rgba::from_u8(94, 88, 92, float_to_u8(220.0 / 255.0 * alpha))
    } else {
        Rgba::from_u8(246, 238, 226, float_to_u8(228.0 / 255.0 * alpha))
    };

    let r = 29.0 * unit;
    cv.fill_ellipse(cx, cy, r + 4.0 * unit, r * 0.92 + 4.0 * unit, rot, rim);
    let wrist = tr(0.0, 29.0);
    cv.fill_ellipse(wrist.0, wrist.1, 28.5 * unit, 22.0 * unit, rot, rim);
    cv.fill_ellipse(cx, cy, r, r * 0.92, rot, fur);
    cv.fill_ellipse(wrist.0, wrist.1, 24.5 * unit, 20.0 * unit, rot, fur);
}

/// Pure pixel rasterizer for the `420×360` screen-glass close-up cat, mist & twin paw-print overlay.
pub fn render_screen_glass_overlay(
    buf: &mut [u8],
    w: usize,
    h: usize,
    params: &ScreenGlassRenderParams<'_>,
) {
    let Some(mut cv) = Canvas::new(buf, w, h) else {
        return;
    };
    cv.clear();
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;

    // 0. Live close-up cat body (skin + accessory) centered & zoomed behind the steamed glass
    if params.cat_alpha > 0.01 {
        if let Some(cat_rgba) = params.cat_rgba {
            if params.cat_w > 0 && params.cat_h > 0 {
                cv.blit_premul_rgba_closeup(
                    cat_rgba,
                    params.cat_w,
                    params.cat_h,
                    params.shake_x,
                    params.shake_y,
                    params.cat_alpha,
                    params.cat_offset_y,
                    params.cat_scale,
                    params.cat_tilt_deg,
                );
            }
        }
    }

    // 1. Warm milky breath fog cloud (layered radial puffs)
    let fa = params.fog_alpha.clamp(0.0, 1.0);
    if fa > 0.015 {
        let u = params.fog_spread.clamp(0.25, 1.6);
        let fx = cx + params.shake_x * 0.3;
        let fy = cy + params.shake_y * 0.3;
        cv.fill_soft_ellipse(
            fx,
            fy,
            138.0 * u,
            94.0 * u,
            0.0,
            Rgba::from_u8(255, 253, 250, float_to_u8(148.0 / 255.0 * fa)),
        );
        cv.fill_soft_ellipse(
            fx - 52.0 * u,
            fy + 16.0 * u,
            92.0 * u,
            62.0 * u,
            -0.12,
            Rgba::from_u8(248, 250, 255, float_to_u8(108.0 / 255.0 * fa)),
        );
        cv.fill_soft_ellipse(
            fx + 56.0 * u,
            fy - 8.0 * u,
            98.0 * u,
            66.0 * u,
            0.10,
            Rgba::from_u8(255, 252, 248, float_to_u8(112.0 / 255.0 * fa)),
        );
        cv.fill_soft_ellipse(
            fx,
            fy - 18.0 * u,
            74.0 * u,
            46.0 * u,
            0.0,
            Rgba::from_u8(255, 255, 255, float_to_u8(98.0 / 255.0 * fa)),
        );
    }

    // 2. Two soft rosy plum-blossom paw prints (with brief slapping cuff when landing)
    for paw in &params.paw_prints {
        let px = cx + paw.dx;
        let py = cy + paw.dy;
        let unit = paw.scale.clamp(0.4, 1.8) * paw.press_pop.clamp(0.5, 1.5);
        if paw.cuff_alpha > 0.015 {
            draw_fluffy_paw_cuff(
                &mut cv,
                px + params.shake_x * 0.6,
                py + params.shake_y * 0.6,
                unit,
                paw.rot_deg,
                paw.cuff_alpha,
                params.dark_fur_cuff,
            );
        }
        if paw.alpha > 0.015 {
            draw_plum_blossom_paw(&mut cv, px, py, unit, paw.rot_deg, paw.alpha);
        }
    }
}

/// Floating `420×360` screen-glass mist & twin rosy paw-print window.
pub struct ScreenGlassOverlay {
    win: LayeredSpriteWindow,
}

impl ScreenGlassOverlay {
    pub fn new() -> windows::core::Result<Self> {
        Ok(Self {
            win: LayeredSpriteWindow::create(GLASS_CANVAS_W, GLASS_CANVAS_H)?,
        })
    }

    pub fn update_centered(
        &mut self,
        center_x: i32,
        center_y: i32,
        params: &ScreenGlassRenderParams<'_>,
    ) -> windows::core::Result<()> {
        let any_paw = params.paw_prints.iter().any(|p| p.alpha > 0.015 || p.cuff_alpha > 0.015);
        let has_cat =
            params.cat_alpha > 0.01 && params.cat_rgba.is_some() && params.cat_w > 0 && params.cat_h > 0;
        if params.fog_alpha <= 0.015 && !any_paw && !has_cat {
            self.win.hide();
            return Ok(());
        }
        let (w, h) = self.win.size();
        if let Some(buf) = self.win.pixels_mut() {
            render_screen_glass_overlay(buf, w as usize, h as usize, params);
        }
        let win_x = center_x - (w as i32) / 2;
        let win_y = center_y - (h as i32) / 2;
        self.win.present_at(win_x, win_y, 255)
    }

    pub fn hide(&mut self) {
        self.win.hide();
    }

    pub fn is_visible(&self) -> bool {
        self.win.is_visible()
    }

    pub fn hwnd(&self) -> HWND {
        self.win.hwnd()
    }
}

// ============================================================================
// 6. WeatherOverlay (Work-area full transparent layer, Off = SW_HIDE 0 CPU)
// ============================================================================

/// Active visual micro-weather mode for `WeatherOverlay`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WeatherVisualMode {
    #[default]
    Off,
    Rain,
    Snow,
    Firefly,
}

/// Diagonal falling rain streak in work-area local coordinates.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RainDropSample {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub len: f32,
    pub alpha: f32,
}

/// Mini ripple arc spawned when a rain drop hits a window top or taskbar floor.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RainSplashSample {
    pub x: f32,
    pub y: f32,
    /// Normalized splash lifetime in `0.0..=1.0`.
    pub life_ratio: f32,
}

/// Soft six-point crystal snowflake in work-area local coordinates.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SnowFlakeSample {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub alpha: f32,
    pub spin_rad: f32,
}

/// Delicate plum-blossom snow paw print in work-area local coordinates.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SnowPawPrintSample {
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    pub rot_deg: f32,
    pub alpha: f32,
}

/// Breathing summer-night warm-gold firefly in work-area local coordinates.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FireflySample {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    /// Breathing glow pulse in `0.0..=1.0`.
    pub pulse: f32,
}

/// Frame snapshot passed into `WeatherOverlay::update` / `render_weather_overlay`.
pub struct WeatherFrameParams<'a> {
    pub mode: WeatherVisualMode,
    pub work_area_left: i32,
    pub work_area_top: i32,
    pub width: u32,
    pub height: u32,
    pub rain_drops: &'a [RainDropSample],
    pub splashes: &'a [RainSplashSample],
    pub snow_flakes: &'a [SnowFlakeSample],
    pub paw_prints: &'a [SnowPawPrintSample],
    pub fireflies: &'a [FireflySample],
}

/// Dirty-rect premultiplied-BGRA weather rasterizer.
/// Clears ONLY `prev_dirty` rectangles (never full-screen `memset`) and writes the
/// new bounding boxes into `cur_dirty` for next frame's minimal clear.
pub fn render_weather_overlay(
    buf: &mut [u8],
    w: usize,
    h: usize,
    params: &WeatherFrameParams<'_>,
    prev_dirty: &[DirtyRect],
    cur_dirty: &mut Vec<DirtyRect>,
) {
    let Some(mut cv) = Canvas::new(buf, w, h) else {
        return;
    };
    for &rect in prev_dirty {
        cv.clear_rect(rect);
    }
    cur_dirty.clear();

    let wu = w as u32;
    let hu = h as u32;

    match params.mode {
        WeatherVisualMode::Off => {}
        WeatherVisualMode::Rain => {
            for d in params.rain_drops {
                if d.alpha <= 0.01 {
                    continue;
                }
                let x2 = d.x + d.vx * (d.len / d.vy.max(100.0));
                let y2 = d.y + d.len;
                let col = Rgba::from_u8(196, 224, 248, float_to_u8(d.alpha));
                cv.stroke_segment(d.x, d.y, x2, y2, 1.35, col);
                push_dirty(
                    cur_dirty,
                    wu,
                    hu,
                    d.x.min(x2) - 3.0,
                    d.y.min(y2) - 3.0,
                    d.x.max(x2) + 3.0,
                    d.y.max(y2) + 3.0,
                );
            }
            for sp in params.splashes {
                let u = sp.life_ratio.clamp(0.0, 1.0);
                let a = (1.0 - u) * 0.65;
                if a <= 0.01 {
                    continue;
                }
                let rx = 2.5 + u * 8.5;
                let ry = 1.4 + u * 3.0;
                cv.stroke_arc(
                    sp.x,
                    sp.y,
                    rx,
                    ry,
                    190.0 * (PI / 180.0),
                    160.0 * (PI / 180.0),
                    1.15,
                    Rgba::from_u8(210, 232, 252, float_to_u8(a)),
                );
                push_dirty(
                    cur_dirty,
                    wu,
                    hu,
                    sp.x - rx - 3.0,
                    sp.y - ry - 3.0,
                    sp.x + rx + 3.0,
                    sp.y + ry + 3.0,
                );
            }
        }
        WeatherVisualMode::Snow => {
            for pp in params.paw_prints {
                if pp.alpha <= 0.02 {
                    continue;
                }
                cv.fill_tiny_paw_print(pp.x, pp.y, pp.scale, pp.rot_deg, pp.alpha);
                let rad = (16.0 * pp.scale.max(0.5)).ceil() + 4.0;
                push_dirty(cur_dirty, wu, hu, pp.x - rad, pp.y - rad, pp.x + rad, pp.y + rad);
            }
            for sf in params.snow_flakes {
                let r = sf.radius.max(0.8);
                let a = sf.alpha.clamp(0.0, 1.0);
                if a <= 0.01 {
                    continue;
                }
                // Soft outer ice-blue glow
                cv.fill_radial_glow(
                    sf.x,
                    sf.y,
                    r * 1.8,
                    Rgba::from_u8(232, 242, 255, float_to_u8(88.0 / 255.0 * a)),
                );
                // Delicate 6-arm crystal snowflake
                let arm_col = Rgba::from_u8(255, 255, 255, float_to_u8(235.0 / 255.0 * a));
                let arm_w = (r * 0.34).clamp(0.85, 1.65);
                for k in 0..3 {
                    let ang = sf.spin_rad + k as f32 * (PI / 3.0);
                    let dx = ang.cos() * r * 1.15;
                    let dy = ang.sin() * r * 1.15;
                    cv.stroke_segment(sf.x - dx, sf.y - dy, sf.x + dx, sf.y + dy, arm_w, arm_col);
                }
                cv.fill_disc(sf.x, sf.y, r * 0.42, arm_col);
                let rad = (r * 2.0).ceil() + 3.0;
                push_dirty(cur_dirty, wu, hu, sf.x - rad, sf.y - rad, sf.x + rad, sf.y + rad);
            }
        }
        WeatherVisualMode::Firefly => {
            for ff in params.fireflies {
                let p = ff.pulse.clamp(0.0, 1.0);
                let halo_r = 16.0 + p * 6.0;
                cv.fill_radial_glow(
                    ff.x,
                    ff.y,
                    halo_r,
                    Rgba::from_u8(255, 232, 134, float_to_u8((145.0 * p + 30.0) / 255.0)),
                );
                cv.fill_disc(
                    ff.x,
                    ff.y,
                    ff.radius.max(1.5),
                    Rgba::from_u8(255, 248, 200, float_to_u8((210.0 + 45.0 * p) / 255.0)),
                );
                let rad = halo_r.ceil() + 4.0;
                push_dirty(cur_dirty, wu, hu, ff.x - rad, ff.y - rad, ff.x + rad, ff.y + rad);
            }
        }
    }
}

/// Returns `true` if `params` contains at least one visible particle for its active weather mode.
pub fn weather_has_visible_particles(params: &WeatherFrameParams<'_>) -> bool {
    match params.mode {
        WeatherVisualMode::Off => false,
        WeatherVisualMode::Rain => {
            params.rain_drops.iter().any(|d| d.alpha > 0.01)
                || params
                    .splashes
                    .iter()
                    .any(|sp| (1.0 - sp.life_ratio.clamp(0.0, 1.0)) * 0.65 > 0.01)
        }
        WeatherVisualMode::Snow => {
            params
                .snow_flakes
                .iter()
                .any(|sf| sf.alpha.clamp(0.0, 1.0) > 0.01)
                || params.paw_prints.iter().any(|pp| pp.alpha > 0.02)
        }
        WeatherVisualMode::Firefly => !params.fireflies.is_empty(),
    }
}

#[inline]
fn should_present_weather_frame(
    prev_had_dirty: bool,
    cur_has_dirty: bool,
    surface_cleared_presented: bool,
    resized: bool,
    origin_changed: bool,
) -> bool {
    prev_had_dirty || cur_has_dirty || !surface_cleared_presented || resized || origin_changed
}

/// Work-area transparent micro-weather overlay window (`Off` => `SW_HIDE`, 0 CPU).
/// Supports negative multi-monitor origins and skips redundant `UpdateLayeredWindow` commits
/// when no visible particles exist and the surface is already presented clean.
pub struct WeatherOverlay {
    win: LayeredSpriteWindow,
    last_mode: WeatherVisualMode,
    last_origin: (i32, i32),
    prev_dirty: Vec<DirtyRect>,
    cur_dirty: Vec<DirtyRect>,
    surface_cleared_presented: bool,
}

impl WeatherOverlay {
    pub fn new(width: u32, height: u32) -> windows::core::Result<Self> {
        Ok(Self {
            win: LayeredSpriteWindow::create(width.max(16), height.max(16))?,
            last_mode: WeatherVisualMode::Off,
            last_origin: (i32::MIN, i32::MIN),
            prev_dirty: Vec::with_capacity(96),
            cur_dirty: Vec::with_capacity(96),
            surface_cleared_presented: true,
        })
    }

    pub fn update(
        &mut self,
        work_x: i32,
        work_y: i32,
        work_w: u32,
        work_h: u32,
        params: &WeatherFrameParams<'_>,
    ) -> windows::core::Result<()> {
        if params.mode == WeatherVisualMode::Off || work_w < 16 || work_h < 16 {
            if self.last_mode != WeatherVisualMode::Off || self.win.is_visible() {
                self.hide();
            }
            return Ok(());
        }

        let resized = self.win.ensure_size(work_w, work_h)?;
        let origin_changed = self.last_origin != (work_x, work_y);
        let mut cleared_mode_dirty = false;
        if resized {
            self.prev_dirty.clear();
            self.cur_dirty.clear();
            self.surface_cleared_presented = false;
            if let Some(buf) = self.win.pixels_mut() {
                buf.fill(0);
            }
        } else if self.last_mode != params.mode {
            // Mode switch: clear previous mode's dirty boxes cleanly once.
            let (w, h) = self.win.size();
            if !self.prev_dirty.is_empty() {
                if let Some(buf) = self.win.pixels_mut() {
                    if let Some(mut cv) = Canvas::new(buf, w as usize, h as usize) {
                        for &r in &self.prev_dirty {
                            cv.clear_rect(r);
                        }
                    }
                }
                self.prev_dirty.clear();
                cleared_mode_dirty = true;
            }
        }
        self.last_mode = params.mode;

        let prev_had_dirty = !self.prev_dirty.is_empty() || cleared_mode_dirty;
        let has_visible = weather_has_visible_particles(params);
        if !should_present_weather_frame(
            prev_had_dirty,
            has_visible,
            self.surface_cleared_presented,
            resized,
            origin_changed,
        ) {
            return Ok(());
        }

        let (w, h) = self.win.size();
        if let Some(buf) = self.win.pixels_mut() {
            render_weather_overlay(
                buf,
                w as usize,
                h as usize,
                params,
                &self.prev_dirty,
                &mut self.cur_dirty,
            );
        }
        let cur_has_dirty = !self.cur_dirty.is_empty();
        core::mem::swap(&mut self.prev_dirty, &mut self.cur_dirty);

        if !should_present_weather_frame(
            prev_had_dirty,
            cur_has_dirty,
            self.surface_cleared_presented,
            resized,
            origin_changed,
        ) {
            return Ok(());
        }

        self.last_origin = (work_x, work_y);
        self.surface_cleared_presented = !cur_has_dirty;
        self.win.present_at(work_x, work_y, 255)
    }

    pub fn hide(&mut self) {
        if !self.prev_dirty.is_empty() {
            let (w, h) = self.win.size();
            if let Some(buf) = self.win.pixels_mut() {
                if let Some(mut cv) = Canvas::new(buf, w as usize, h as usize) {
                    for &r in &self.prev_dirty {
                        cv.clear_rect(r);
                    }
                }
            }
            self.prev_dirty.clear();
            self.cur_dirty.clear();
        }
        self.last_mode = WeatherVisualMode::Off;
        self.last_origin = (i32::MIN, i32::MIN);
        self.surface_cleared_presented = true;
        self.win.hide();
    }

    pub fn is_visible(&self) -> bool {
        self.win.is_visible()
    }

    pub fn hwnd(&self) -> HWND {
        self.win.hwnd()
    }
}

// ============================================================================
// 7. ClipFishOverlay (120×120) — Ctrl+V 0.28s tossed mini fish + stardust burst
// ============================================================================

/// Pure visual parameters for the `Ctrl+V` tossed mini dried fish & stardust burst.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipFishRenderParams {
    pub elapsed_sec: f32,
    pub start_x: f32,
    pub start_y: f32,
    pub target_x: f32,
    pub target_y: f32,
    pub scale: f32,
    pub alpha: f32,
}

impl Default for ClipFishRenderParams {
    fn default() -> Self {
        Self {
            elapsed_sec: 0.14,
            start_x: 0.0,
            start_y: 0.0,
            target_x: 160.0,
            target_y: 40.0,
            scale: 0.78,
            alpha: 1.0,
        }
    }
}

impl ClipFishRenderParams {
    fn arc_lift(&self) -> f32 {
        let s = self.scale.clamp(0.50, 1.50);
        let dx = self.target_x - self.start_x;
        let dy = self.target_y - self.start_y;
        let dist = (dx * dx + dy * dy).sqrt();
        (dist * 0.22).clamp(28.0 * s, 112.0 * s)
    }

    /// Evaluates screen-space flight position for normalized flight time `u in 0..=1`.
    pub fn eval_flight_point(&self, u: f32) -> (f32, f32) {
        let uc = u.clamp(0.0, 1.0);
        let e = uc * uc * (3.0 - 2.0 * uc);
        let x = self.start_x + (self.target_x - self.start_x) * e;
        let y = self.start_y + (self.target_y - self.start_y) * e
            - 4.0 * uc * (1.0 - uc) * self.arc_lift();
        (x, y)
    }

    /// Evaluates the current overlay center in screen space.
    pub fn eval_center(&self) -> (f32, f32) {
        if self.elapsed_sec < CLIP_FLIGHT_DURATION {
            self.eval_flight_point((self.elapsed_sec / CLIP_FLIGHT_DURATION).clamp(0.0, 1.0))
        } else {
            (self.target_x, self.target_y)
        }
    }
}

fn draw_mini_fish(
    cv: &mut Canvas<'_>,
    cx: f32,
    cy: f32,
    length_px: f32,
    rot_deg: f32,
    alpha: f32,
) {
    if alpha <= 0.01 || length_px <= 2.0 {
        return;
    }
    let a = alpha.clamp(0.0, 1.0);
    let u = length_px / 28.0;
    let rot = rot_deg * (PI / 180.0);
    let (sr, cr) = rot.sin_cos();

    let xform = |lx: f32, ly: f32| {
        let (rx, ry) = rotate_pt(lx, ly, cr, sr);
        (cx + rx, cy + ry)
    };
    let inv_local_y = |px: f32, py: f32| {
        let (_, ry) = rotate_pt(px - cx, py - cy, cr, -sr);
        ry
    };

    let mut fish = Vec::with_capacity(30);
    let p0 = xform(-13.8 * u, 0.2 * u);
    fish.push(p0);
    push_cubic_samples(
        &mut fish,
        p0,
        xform(-11.4 * u, -5.6 * u),
        xform(1.8 * u, -5.8 * u),
        xform(7.2 * u, -1.7 * u),
        6,
    );
    push_cubic_samples(
        &mut fish,
        xform(7.2 * u, -1.7 * u),
        xform(10.8 * u, -5.2 * u),
        xform(14.0 * u, -5.8 * u),
        xform(13.8 * u, -2.5 * u),
        4,
    );
    fish.push(xform(10.6 * u, 0.0));
    fish.push(xform(13.8 * u, 2.5 * u));
    push_cubic_samples(
        &mut fish,
        xform(13.8 * u, 2.5 * u),
        xform(14.0 * u, 5.8 * u),
        xform(10.8 * u, 5.2 * u),
        xform(7.2 * u, 1.7 * u),
        4,
    );
    push_cubic_samples(
        &mut fish,
        xform(7.2 * u, 1.7 * u),
        xform(1.8 * u, 5.8 * u),
        xform(-11.4 * u, 5.6 * u),
        p0,
        6,
    );

    let dorsal = [
        xform(-3.4 * u, -3.8 * u),
        xform(-0.6 * u, -7.2 * u),
        xform(3.2 * u, -3.5 * u),
    ];

    let out_w = (2.8 * u).max(1.8);
    let outline_col = Rgba::from_u8(255, 252, 245, 244).with_alpha_mul(a);
    cv.stroke_polyline(&dorsal, out_w, true, outline_col);
    cv.stroke_polyline(&fish, out_w, true, outline_col);

    cv.fill_polygon(&dorsal, Rgba::from_u8(232, 148, 42, 250).with_alpha_mul(a));
    cv.fill_polygon_grad3(
        &fish,
        Rgba::from_u8(255, 232, 142, 255).with_alpha_mul(a),
        Rgba::from_u8(244, 172, 54, 255).with_alpha_mul(a),
        Rgba::from_u8(192, 106, 22, 255).with_alpha_mul(a),
        0.56,
        |px, py| ((inv_local_y(px, py) + 6.2 * u) / (12.4 * u)).clamp(0.0, 1.0),
    );
    cv.stroke_polyline(&fish, (1.05 * u).max(0.8), true, Rgba::from_u8(138, 72, 14, 215).with_alpha_mul(a));

    // Glossy top sheen along roasted back
    let hi = xform(-2.7 * u, -2.4 * u);
    cv.fill_ellipse(
        hi.0,
        hi.1,
        6.1 * u,
        1.1 * u,
        rot,
        Rgba::from_u8(255, 252, 232, 148).with_alpha_mul(a),
    );

    // Subtle gill arc
    let mut gill = Vec::with_capacity(7);
    let half = 66.0 * (PI / 180.0);
    for i in 0..=6 {
        let ang = -half + (half * 2.0) * (i as f32 / 6.0);
        gill.push(xform(-6.0 * u + ang.cos() * 2.2 * u, ang.sin() * 3.1 * u));
    }
    cv.stroke_polyline(&gill, (0.95 * u).max(0.7), false, Rgba::from_u8(144, 76, 16, 178).with_alpha_mul(a));

    // Tiny crisp eye
    let eye = xform(-9.4 * u, -0.8 * u);
    let er = (1.55 * u).max(1.0);
    cv.fill_disc(eye.0, eye.1, er, Rgba::from_u8(255, 252, 244, 252).with_alpha_mul(a));
    cv.fill_disc(eye.0, eye.1, er * 0.62, Rgba::from_u8(52, 32, 18, 255).with_alpha_mul(a));
    let gl = xform(-9.4 * u - 0.25 * u, -0.8 * u - 0.38 * u);
    cv.fill_disc(gl.0, gl.1, er * 0.24, Rgba::from_u8(255, 255, 255, 245).with_alpha_mul(a));
}

/// Pure pixel rasterizer for the `Ctrl+V` tossed mini dried fish & stardust burst (`120×120`).
pub fn render_clip_fish_overlay(buf: &mut [u8], w: usize, h: usize, params: &ClipFishRenderParams) {
    let Some(mut cv) = Canvas::new(buf, w, h) else {
        return;
    };
    cv.clear();
    let alpha = params.alpha.clamp(0.0, 1.0);
    if alpha <= 0.005 || params.elapsed_sec < 0.0 || params.elapsed_sec >= CLIP_TOTAL_DURATION {
        return;
    }

    let s = params.scale.clamp(0.50, 1.50);
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;

    if params.elapsed_sec < CLIP_FLIGHT_DURATION {
        let u = (params.elapsed_sec / CLIP_FLIGHT_DURATION).clamp(0.0, 1.0);
        let (sx, sy) = params.eval_flight_point(u);

        // 3-point warm-gold glow trail along the flight arc
        for i in (1..=3).rev() {
            let tu = u - i as f32 * 0.075;
            if tu <= 0.0 {
                continue;
            }
            let (tx, ty) = params.eval_flight_point(tu);
            let ox = tx - sx;
            let oy = ty - sy;
            if ox.abs() < w as f32 * 0.45 && oy.abs() < h as f32 * 0.45 {
                let ta = (1.0 - i as f32 * 0.28) * 0.55 * alpha;
                let tr = (5.0 - i as f32 * 1.1) * s;
                cv.fill_radial_glow(
                    cx + ox,
                    cy + oy,
                    tr * 1.35,
                    Rgba::from_u8(255, 228, 152, float_to_u8(210.0 / 255.0 * ta)),
                );
            }
        }

        let fish_len = 22.0 * s * (1.0 + 0.14 * (u * PI).sin());
        let dir = if params.target_x >= params.start_x { 1.0 } else { -1.0 };
        let rot = dir * (-14.0 + 216.0 * u);
        draw_mini_fish(&mut cv, cx, cy, fish_len, rot, alpha);
    } else {
        // Warm golden arrival ripple + 7 stardust diamonds
        let p = ((params.elapsed_sec - CLIP_FLIGHT_DURATION) / CLIP_BURST_DURATION).clamp(0.0, 1.0);
        let ease_out = 1.0 - (1.0 - p) * (1.0 - p);
        let fade = (1.0 - p) * alpha;
        let ring_r = (8.0 + 26.0 * ease_out) * s;
        cv.stroke_ellipse(
            cx,
            cy,
            ring_r,
            ring_r,
            0.0,
            (2.4 * s * (1.0 - p * 0.5)).max(1.2),
            Rgba::from_u8(255, 224, 148, float_to_u8(145.0 / 255.0 * fade)),
        );

        const SPARK_ANGLES: [f32; 7] = [0.15, 1.05, 1.98, 2.86, 3.74, 4.62, 5.48];
        const SPARK_SPEEDS: [f32; 7] = [30.0, 36.0, 26.0, 34.0, 29.0, 38.0, 31.0];
        const SPARK_RADII: [f32; 7] = [3.2, 2.4, 2.8, 3.4, 2.2, 2.9, 2.5];

        for i in 0..7 {
            let dist = SPARK_SPEEDS[i] * s * ease_out;
            let px = cx + SPARK_ANGLES[i].cos() * dist;
            let py = cy + SPARK_ANGLES[i].sin() * dist;
            let sr = SPARK_RADII[i] * s * (1.0 - p * 0.55);
            let col = if i % 2 == 0 {
                Rgba::from_u8(255, 245, 206, float_to_u8(235.0 / 255.0 * fade))
            } else {
                Rgba::from_u8(255, 206, 118, float_to_u8(225.0 / 255.0 * fade))
            };
            cv.fill_spark_diamond(px, py, sr, col);
        }
    }
}

/// Floating `120×120` `Ctrl+V` mini dried fish & stardust burst window.
pub struct ClipFishOverlay {
    win: LayeredSpriteWindow,
}

impl ClipFishOverlay {
    pub fn new() -> windows::core::Result<Self> {
        Ok(Self {
            win: LayeredSpriteWindow::create(CLIP_FISH_CANVAS_W, CLIP_FISH_CANVAS_H)?,
        })
    }

    pub fn update(&mut self, params: &ClipFishRenderParams) -> windows::core::Result<()> {
        if params.alpha <= 0.005 || params.elapsed_sec < 0.0 || params.elapsed_sec >= CLIP_TOTAL_DURATION {
            self.win.hide();
            return Ok(());
        }
        let (w, h) = self.win.size();
        if let Some(buf) = self.win.pixels_mut() {
            render_clip_fish_overlay(buf, w as usize, h as usize, params);
        }
        let (cx, cy) = params.eval_center();
        let win_x = (cx - w as f32 * 0.5).round() as i32;
        let win_y = (cy - h as f32 * 0.5).round() as i32;
        self.win.present_at(win_x, win_y, 255)
    }

    pub fn hide(&mut self) {
        self.win.hide();
    }

    pub fn is_visible(&self) -> bool {
        self.win.is_visible()
    }

    pub fn hwnd(&self) -> HWND {
        self.win.hwnd()
    }
}

// ============================================================================
// 8. ToyOverlaySuite — Lazy-created coordinator for all 7 click-through layers
// ============================================================================

/// Lazy-allocated suite bundling all 7 click-through toy and micro-weather overlays.
/// Zero HWNDs or DIB buffers are created until an overlay is actually displayed.
#[derive(Default)]
pub struct ToyOverlaySuite {
    treat: Option<TreatOverlay>,
    laser: Option<LaserOverlay>,
    yarn: Option<YarnOverlay>,
    fish_tug: Option<FishTugOverlay>,
    screen_glass: Option<ScreenGlassOverlay>,
    weather: Option<WeatherOverlay>,
    clip_fish: Option<ClipFishOverlay>,
}

impl ToyOverlaySuite {
    /// Creates an empty suite with zero native window allocations.
    pub const fn new() -> Self {
        Self {
            treat: None,
            laser: None,
            yarn: None,
            fish_tug: None,
            screen_glass: None,
            weather: None,
            clip_fish: None,
        }
    }

    pub fn update_treat(&mut self, win_x: i32, win_y: i32, params: &TreatRenderParams) -> windows::core::Result<()> {
        if params.fade_alpha <= 0.01 || params.fade_scale <= 0.05 {
            self.hide_treat();
            return Ok(());
        }
        if self.treat.is_none() {
            self.treat = Some(TreatOverlay::new()?);
        }
        if let Some(ov) = self.treat.as_mut() {
            ov.update(win_x, win_y, params)?;
        }
        Ok(())
    }

    /// Presents the treat overlay aligned so the squeezed puree tip matches `(tip_x, tip_y)`.
    pub fn update_treat_at_tip(
        &mut self,
        tip_x: f32,
        tip_y: f32,
        params: &TreatRenderParams,
    ) -> windows::core::Result<()> {
        let (win_x, win_y) = treat_window_origin_for_tip(tip_x, tip_y, params);
        self.update_treat(win_x, win_y, params)
    }

    pub fn hide_treat(&mut self) {
        if let Some(ov) = self.treat.as_mut() {
            ov.hide();
        }
    }

    pub fn update_laser(&mut self, dot_x: f32, dot_y: f32, params: &LaserRenderParams) -> windows::core::Result<()> {
        if params.alpha <= 0.005 {
            self.hide_laser();
            return Ok(());
        }
        if self.laser.is_none() {
            self.laser = Some(LaserOverlay::new()?);
        }
        if let Some(ov) = self.laser.as_mut() {
            ov.update_at(dot_x, dot_y, params)?;
        }
        Ok(())
    }

    pub fn hide_laser(&mut self) {
        if let Some(ov) = self.laser.as_mut() {
            ov.hide();
        }
    }

    pub fn update_yarn(&mut self, ball_x: f32, ball_y: f32, params: &YarnRenderParams) -> windows::core::Result<()> {
        if params.fade_alpha <= 0.005 {
            self.hide_yarn();
            return Ok(());
        }
        if self.yarn.is_none() {
            self.yarn = Some(YarnOverlay::new()?);
        }
        if let Some(ov) = self.yarn.as_mut() {
            ov.update_at(ball_x, ball_y, params)?;
        }
        Ok(())
    }

    pub fn hide_yarn(&mut self) {
        if let Some(ov) = self.yarn.as_mut() {
            ov.hide();
        }
    }

    pub fn update_fish_tug(
        &mut self,
        center_x: f32,
        center_y: f32,
        req_w: u32,
        req_h: u32,
        params: &FishTugRenderParams,
    ) -> windows::core::Result<()> {
        if params.alpha <= 0.01 && params.crumb_count == 0 {
            self.hide_fish_tug();
            return Ok(());
        }
        if self.fish_tug.is_none() {
            self.fish_tug = Some(FishTugOverlay::new()?);
        }
        if let Some(ov) = self.fish_tug.as_mut() {
            ov.update(center_x, center_y, req_w, req_h, params)?;
        }
        Ok(())
    }

    pub fn hide_fish_tug(&mut self) {
        if let Some(ov) = self.fish_tug.as_mut() {
            ov.hide();
        }
    }

    pub fn update_screen_glass(
        &mut self,
        center_x: i32,
        center_y: i32,
        params: &ScreenGlassRenderParams<'_>,
    ) -> windows::core::Result<()> {
        let any_paw = params.paw_prints.iter().any(|p| p.alpha > 0.015 || p.cuff_alpha > 0.015);
        let has_cat =
            params.cat_alpha > 0.01 && params.cat_rgba.is_some() && params.cat_w > 0 && params.cat_h > 0;
        if params.fog_alpha <= 0.015 && !any_paw && !has_cat {
            self.hide_screen_glass();
            return Ok(());
        }
        if self.screen_glass.is_none() {
            self.screen_glass = Some(ScreenGlassOverlay::new()?);
        }
        if let Some(ov) = self.screen_glass.as_mut() {
            ov.update_centered(center_x, center_y, params)?;
        }
        Ok(())
    }

    pub fn hide_screen_glass(&mut self) {
        if let Some(ov) = self.screen_glass.as_mut() {
            ov.hide();
        }
    }

    pub fn update_weather(&mut self, params: &WeatherFrameParams<'_>) -> windows::core::Result<()> {
        self.update_weather_rect(
            params.work_area_left,
            params.work_area_top,
            params.width,
            params.height,
            params,
        )
    }

    pub fn update_weather_rect(
        &mut self,
        work_x: i32,
        work_y: i32,
        work_w: u32,
        work_h: u32,
        params: &WeatherFrameParams<'_>,
    ) -> windows::core::Result<()> {
        if params.mode == WeatherVisualMode::Off || work_w < 16 || work_h < 16 {
            self.hide_weather();
            return Ok(());
        }
        if self.weather.is_none() {
            self.weather = Some(WeatherOverlay::new(work_w, work_h)?);
        }
        if let Some(ov) = self.weather.as_mut() {
            ov.update(work_x, work_y, work_w, work_h, params)?;
        }
        Ok(())
    }

    pub fn hide_weather(&mut self) {
        if let Some(ov) = self.weather.as_mut() {
            ov.hide();
        }
    }

    pub fn update_clip_fish(&mut self, params: &ClipFishRenderParams) -> windows::core::Result<()> {
        if params.alpha <= 0.005 || params.elapsed_sec < 0.0 || params.elapsed_sec >= CLIP_TOTAL_DURATION {
            self.hide_clip_fish();
            return Ok(());
        }
        if self.clip_fish.is_none() {
            self.clip_fish = Some(ClipFishOverlay::new()?);
        }
        if let Some(ov) = self.clip_fish.as_mut() {
            ov.update(params)?;
        }
        Ok(())
    }

    pub fn hide_clip_fish(&mut self) {
        if let Some(ov) = self.clip_fish.as_mut() {
            ov.hide();
        }
    }

    /// Hides the 6 interactive toy overlays while leaving ambient micro-weather running.
    pub fn hide_interactive_toys(&mut self) {
        self.hide_treat();
        self.hide_laser();
        self.hide_yarn();
        self.hide_fish_tug();
        self.hide_screen_glass();
        self.hide_clip_fish();
    }

    /// Immediately hides every created overlay (`SW_HIDE`, 0 CPU).
    pub fn hide_all(&mut self) {
        self.hide_interactive_toys();
        self.hide_weather();
    }

    /// Returns handles of all currently visible toy/weather overlays for z-order syncing.
    pub fn active_hwnds(&self) -> Vec<HWND> {
        let mut out = Vec::new();
        if let Some(ov) = self.treat.as_ref() {
            if ov.is_visible() {
                out.push(ov.hwnd());
            }
        }
        if let Some(ov) = self.laser.as_ref() {
            if ov.is_visible() {
                out.push(ov.hwnd());
            }
        }
        if let Some(ov) = self.yarn.as_ref() {
            if ov.is_visible() {
                out.push(ov.hwnd());
            }
        }
        if let Some(ov) = self.fish_tug.as_ref() {
            if ov.is_visible() {
                out.push(ov.hwnd());
            }
        }
        if let Some(ov) = self.screen_glass.as_ref() {
            if ov.is_visible() {
                out.push(ov.hwnd());
            }
        }
        if let Some(ov) = self.weather.as_ref() {
            if ov.is_visible() {
                out.push(ov.hwnd());
            }
        }
        if let Some(ov) = self.clip_fish.as_ref() {
            if ov.is_visible() {
                out.push(ov.hwnd());
            }
        }
        out
    }
}

impl Drop for ToyOverlaySuite {
    fn drop(&mut self) {
        self.hide_all();
    }
}

// ============================================================================
// Unit tests: pure pixel rasterizers & premultiplied BGRA invariant
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_premultiplied_and_non_empty(name: &str, buf: &[u8]) -> usize {
        assert_eq!(buf.len() % 4, 0, "{name}: buffer length must be a multiple of 4");
        let mut non_empty = 0usize;
        for (idx, px) in buf.chunks_exact(4).enumerate() {
            let b = px[0];
            let g = px[1];
            let r = px[2];
            let a = px[3];
            assert!(
                b <= a && g <= a && r <= a,
                "{name}: premultiplied invariant violated at px {idx}: BGRA=({b},{g},{r},{a})"
            );
            if a > 0 {
                non_empty += 1;
            }
        }
        assert!(non_empty > 0, "{name}: expected non-empty rendered pixels");
        non_empty
    }

    fn assert_premultiplied_all_zero(name: &str, buf: &[u8]) {
        assert_eq!(buf.len() % 4, 0, "{name}: buffer length must be a multiple of 4");
        for (idx, px) in buf.chunks_exact(4).enumerate() {
            assert_eq!(px, &[0, 0, 0, 0], "{name}: expected zero pixel at {idx}, got {px:?}");
        }
    }

    #[test]
    fn treat_overlay_premultiplied_non_empty() {
        let mut buf = vec![0u8; (TREAT_CANVAS_W * TREAT_CANVAS_H * 4) as usize];
        let params = TreatRenderParams {
            progress: 0.35,
            time_sec: 0.42,
            rot_deg: 42.0,
            fade_scale: 1.0,
            fade_alpha: 1.0,
        };
        render_treat_overlay(&mut buf, TREAT_CANVAS_W as usize, TREAT_CANVAS_H as usize, &params);
        let count_mid = assert_premultiplied_and_non_empty("treat_mid", &buf);
        assert!(count_mid > 400, "treat stick should cover a substantial area, got {count_mid}");

        let empty_params = TreatRenderParams {
            fade_alpha: 0.0,
            ..params
        };
        render_treat_overlay(&mut buf, TREAT_CANVAS_W as usize, TREAT_CANVAS_H as usize, &empty_params);
        assert_premultiplied_all_zero("treat_hidden", &buf);
    }

    #[test]
    fn laser_overlay_trail_and_glow() {
        let mut buf = vec![0u8; (LASER_CANVAS_W * LASER_CANVAS_H * 4) as usize];
        let params = LaserRenderParams {
            trail: [
                LaserTrailSample { dx: -8.0, dy: -4.0, age: 0.02 },
                LaserTrailSample { dx: -16.0, dy: -8.0, age: 0.05 },
                LaserTrailSample { dx: -24.0, dy: -12.0, age: 0.08 },
                LaserTrailSample { dx: -32.0, dy: -16.0, age: 0.11 },
            ],
            trail_count: 4,
            time_sec: 0.25,
            alpha: 1.0,
        };
        render_laser_overlay(&mut buf, LASER_CANVAS_W as usize, LASER_CANVAS_H as usize, &params);
        let count = assert_premultiplied_and_non_empty("laser", &buf);
        assert!(count > 120, "laser dot + trail should be visible, got {count}");
    }

    #[test]
    fn yarn_overlay_both_palettes() {
        let mut buf = vec![0u8; (YARN_CANVAS_W * YARN_CANVAS_H * 4) as usize];
        for variant in [0u8, 1u8] {
            let params = YarnRenderParams {
                scale: 0.90,
                angle_rad: 0.85,
                height_above_floor: 18.0,
                color_variant: variant,
                tail_offsets: [(-20.0, 6.0), (-29.0, 10.0), (-38.0, 13.0), (-47.0, 14.0)],
                tail_valid: true,
                fade_alpha: 0.95,
            };
            render_yarn_overlay(&mut buf, YARN_CANVAS_W as usize, YARN_CANVAS_H as usize, &params);
            let count = assert_premultiplied_and_non_empty("yarn", &buf);
            assert!(count > 600, "yarn ball variant {variant} too sparse: {count}");
        }
    }

    #[test]
    fn fish_tug_overlay_whole_and_split() {
        let mut buf = vec![0u8; (FISH_TUG_DEFAULT_W * FISH_TUG_DEFAULT_H * 4) as usize];
        let mut crumbs = [FishCrumbSample::default(); FISH_MAX_CRUMBS];
        crumbs[0] = FishCrumbSample {
            dx: -12.0,
            dy: -16.0,
            radius: 3.0,
            life_ratio: 0.2,
            alt_color: false,
        };
        crumbs[1] = FishCrumbSample {
            dx: 18.0,
            dy: -10.0,
            radius: 2.5,
            life_ratio: 0.4,
            alt_color: true,
        };

        let whole = FishTugRenderParams {
            mode: FishTugVisual::Whole {
                rot_deg: -6.0,
                stretch_x: 1.15,
                height_above_floor: 10.0,
                show_spark: true,
            },
            scale: 0.88,
            alpha: 1.0,
            time_sec: 0.35,
            crumbs,
            crumb_count: 2,
        };
        render_fish_tug_overlay(&mut buf, FISH_TUG_DEFAULT_W as usize, FISH_TUG_DEFAULT_H as usize, &whole);
        let cw = assert_premultiplied_and_non_empty("fish_whole", &buf);
        assert!(cw > 500, "whole dried fish too sparse: {cw}");

        let split = FishTugRenderParams {
            mode: FishTugVisual::SplitHalves {
                left_dx: -38.0,
                left_dy: 2.0,
                left_rot_deg: -14.0,
                right_dx: 38.0,
                right_dy: -2.0,
                right_rot_deg: 16.0,
                half_scale: 0.95,
            },
            scale: 0.88,
            alpha: 1.0,
            time_sec: 0.70,
            crumbs,
            crumb_count: 2,
        };
        render_fish_tug_overlay(&mut buf, FISH_TUG_DEFAULT_W as usize, FISH_TUG_DEFAULT_H as usize, &split);
        let cs = assert_premultiplied_and_non_empty("fish_split", &buf);
        assert!(cs > 400, "split dried fish too sparse: {cs}");
    }

    #[test]
    fn screen_glass_overlay_timeline() {
        let mut buf = vec![0u8; (GLASS_CANVAS_W * GLASS_CANVAS_H * 4) as usize];
        let mid = ScreenGlassRenderParams::from_elapsed(1.35);
        render_screen_glass_overlay(&mut buf, GLASS_CANVAS_W as usize, GLASS_CANVAS_H as usize, &mid);
        let count = assert_premultiplied_and_non_empty("screen_glass_mid", &buf);
        assert!(count > 5000, "screen glass fog + 2 paws should be large, got {count}");

        let ended = ScreenGlassRenderParams::from_elapsed(GLASS_TOTAL_DURATION + 0.1);
        render_screen_glass_overlay(&mut buf, GLASS_CANVAS_W as usize, GLASS_CANVAS_H as usize, &ended);
        assert_premultiplied_all_zero("screen_glass_end", &buf);
    }

    #[test]
    fn weather_overlay_modes_and_dirty_clear() {
        let (w, h) = (320usize, 200usize);
        let mut buf = vec![0u8; w * h * 4];
        let mut prev_dirty = Vec::new();
        let mut cur_dirty = Vec::new();

        let rain = [RainDropSample {
            x: 120.0,
            y: 60.0,
            vx: -48.0,
            vy: 420.0,
            len: 18.0,
            alpha: 0.55,
        }];
        let splashes = [RainSplashSample {
            x: 110.0,
            y: 190.0,
            life_ratio: 0.35,
        }];
        let snow = [SnowFlakeSample {
            x: 80.0,
            y: 50.0,
            radius: 4.0,
            alpha: 0.85,
            spin_rad: 0.4,
        }];
        let paws = [SnowPawPrintSample {
            x: 180.0,
            y: 165.0,
            scale: 1.0,
            rot_deg: -12.0,
            alpha: 0.72,
        }];
        let fireflies = [FireflySample {
            x: 240.0,
            y: 140.0,
            radius: 3.5,
            pulse: 0.8,
        }];

        let p_rain = WeatherFrameParams {
            mode: WeatherVisualMode::Rain,
            work_area_left: 0,
            work_area_top: 0,
            width: w as u32,
            height: h as u32,
            rain_drops: &rain,
            splashes: &splashes,
            snow_flakes: &[],
            paw_prints: &[],
            fireflies: &[],
        };
        render_weather_overlay(&mut buf, w, h, &p_rain, &prev_dirty, &mut cur_dirty);
        assert_premultiplied_and_non_empty("weather_rain", &buf);
        core::mem::swap(&mut prev_dirty, &mut cur_dirty);

        let p_snow = WeatherFrameParams {
            mode: WeatherVisualMode::Snow,
            rain_drops: &[],
            splashes: &[],
            snow_flakes: &snow,
            paw_prints: &paws,
            ..p_rain
        };
        render_weather_overlay(&mut buf, w, h, &p_snow, &prev_dirty, &mut cur_dirty);
        assert_premultiplied_and_non_empty("weather_snow", &buf);
        core::mem::swap(&mut prev_dirty, &mut cur_dirty);

        let p_ff = WeatherFrameParams {
            mode: WeatherVisualMode::Firefly,
            snow_flakes: &[],
            paw_prints: &[],
            fireflies: &fireflies,
            ..p_rain
        };
        render_weather_overlay(&mut buf, w, h, &p_ff, &prev_dirty, &mut cur_dirty);
        assert_premultiplied_and_non_empty("weather_firefly", &buf);
        core::mem::swap(&mut prev_dirty, &mut cur_dirty);

        let p_off = WeatherFrameParams {
            mode: WeatherVisualMode::Off,
            fireflies: &[],
            ..p_ff
        };
        render_weather_overlay(&mut buf, w, h, &p_off, &prev_dirty, &mut cur_dirty);
        assert_premultiplied_all_zero("weather_off_cleared", &buf);
    }

    #[test]
    fn clip_fish_overlay_flight_and_burst() {
        let mut buf = vec![0u8; (CLIP_FISH_CANVAS_W * CLIP_FISH_CANVAS_H * 4) as usize];
        let flight = ClipFishRenderParams {
            elapsed_sec: 0.14,
            start_x: 100.0,
            start_y: 200.0,
            target_x: 260.0,
            target_y: 180.0,
            scale: 1.0,
            alpha: 1.0,
        };
        let (fx, fy) = flight.eval_center();
        assert!(fy < 190.0, "flight arc should lift upward, got ({fx}, {fy})");

        render_clip_fish_overlay(&mut buf, CLIP_FISH_CANVAS_W as usize, CLIP_FISH_CANVAS_H as usize, &flight);
        assert_premultiplied_and_non_empty("clip_fish_flight", &buf);

        let burst = ClipFishRenderParams {
            elapsed_sec: CLIP_FLIGHT_DURATION + 0.12,
            ..flight
        };
        render_clip_fish_overlay(&mut buf, CLIP_FISH_CANVAS_W as usize, CLIP_FISH_CANVAS_H as usize, &burst);
        assert_premultiplied_and_non_empty("clip_fish_burst", &buf);
    }

    #[test]
    fn screen_glass_closeup_cat_preserves_premul_invariant_and_layers_fog_and_paws() {
        // 32x32 synthetic premultiplied RGBA cat bitmap with semi-transparent rim and opaque core.
        let (cw, ch) = (32u32, 32u32);
        let mut cat_rgba = vec![0u8; (cw * ch * 4) as usize];
        for y in 6..26 {
            for x in 6..26 {
                let o = ((y * cw + x) * 4) as usize;
                let a = if x == 6 || x == 25 || y == 6 || y == 25 { 140u8 } else { 240u8 };
                // Premultiplied warm orange fur (r <= a, g <= a, b <= a)
                cat_rgba[o] = ((230u16 * a as u16) / 255) as u8;
                cat_rgba[o + 1] = ((150u16 * a as u16) / 255) as u8;
                cat_rgba[o + 2] = ((80u16 * a as u16) / 255) as u8;
                cat_rgba[o + 3] = a;
            }
        }

        let mut buf_cat_only = vec![0u8; (GLASS_CANVAS_W * GLASS_CANVAS_H * 4) as usize];
        let mut params = ScreenGlassRenderParams::from_elapsed(0.15); // before fog/paws
        params.cat_rgba = Some(&cat_rgba);
        params.cat_w = cw;
        params.cat_h = ch;
        render_screen_glass_overlay(
            &mut buf_cat_only,
            GLASS_CANVAS_W as usize,
            GLASS_CANVAS_H as usize,
            &params,
        );
        let cat_px = assert_premultiplied_and_non_empty("screen_glass_cat_only", &buf_cat_only);
        assert!(cat_px > 20_000, "enlarged close-up cat should fill center area, got {cat_px}");

        // Now render mid-animation with fog + twin paw prints layered ON TOP of the close-up cat.
        let mut buf_full = vec![0u8; (GLASS_CANVAS_W * GLASS_CANVAS_H * 4) as usize];
        let mut mid = ScreenGlassRenderParams::from_elapsed(1.35);
        mid.cat_rgba = Some(&cat_rgba);
        mid.cat_w = cw;
        mid.cat_h = ch;
        render_screen_glass_overlay(
            &mut buf_full,
            GLASS_CANVAS_W as usize,
            GLASS_CANVAS_H as usize,
            &mid,
        );
        let full_px = assert_premultiplied_and_non_empty("screen_glass_cat_plus_fog_paws", &buf_full);
        assert!(full_px >= cat_px);
        assert_ne!(buf_full, buf_cat_only, "fog and paw prints must composite over the close-up cat");
    }

    #[test]
    fn treat_overlay_tip_stays_aligned_across_progress_and_angles() {
        let mut buf = vec![0u8; (TREAT_CANVAS_W * TREAT_CANVAS_H * 4) as usize];
        let origin = glam::Vec2::new(
            TREAT_CANVAS_W as f32 * 0.5,
            TREAT_CANVAS_H as f32 * 0.5,
        );

        for progress in [0.0f32, 0.45, 0.85] {
            for rot_deg in [0.0f32, 42.0, 135.0, -35.0] {
                let params = TreatRenderParams {
                    progress,
                    time_sec: 0.0,
                    rot_deg,
                    fade_scale: 1.0,
                    fade_alpha: 1.0,
                };
                let (wx, wy) = treat_window_origin_for_tip(512.0, 340.0, &params);
                let (tx, ty) = treat_tip_position_screen(wx as f32, wy as f32, &params);
                assert!((tx - 512.0).abs() <= 0.6);
                assert!((ty - 340.0).abs() <= 0.6);

                render_treat_overlay(
                    &mut buf,
                    TREAT_CANVAS_W as usize,
                    TREAT_CANVAS_H as usize,
                    &params,
                );
                assert_premultiplied_and_non_empty("treat_aligned", &buf);

                let local_tip = cat_core::toys::treat_tip_position(
                    origin,
                    rot_deg.to_radians(),
                    params.fade_scale,
                    1.0 - progress,
                );
                let px = local_tip.x.round().clamp(0.0, (TREAT_CANVAS_W - 1) as f32) as usize;
                let py = local_tip.y.round().clamp(0.0, (TREAT_CANVAS_H - 1) as f32) as usize;
                let tip_idx = (py * TREAT_CANVAS_W as usize + px) * 4;
                let tip_alpha = buf[tip_idx + 3];
                assert!(
                    tip_alpha >= 200,
                    "puree mouth must align 1:1 with cat_core::toys::treat_tip_position for progress={progress}, rot={rot_deg}, got alpha={tip_alpha}"
                );
            }
        }
    }

    #[test]
    fn weather_quiet_frame_dedup_and_negative_origin_support() {
        let empty_rain = WeatherFrameParams {
            mode: WeatherVisualMode::Rain,
            work_area_left: -1920,
            work_area_top: -120,
            width: 1920,
            height: 1040,
            rain_drops: &[],
            splashes: &[],
            snow_flakes: &[],
            paw_prints: &[],
            fireflies: &[],
        };
        assert!(!weather_has_visible_particles(&empty_rain));

        // Frame where previous frame was already presented clean and no particles exist -> skip!
        assert!(!should_present_weather_frame(false, false, true, false, false));
        // Transition frame where previous frame had particles -> must present once to clear!
        assert!(should_present_weather_frame(true, false, false, false, false));
        // Negative monitor origin switch -> must present!
        assert!(should_present_weather_frame(false, false, true, false, true));
        // Active particles -> must present!
        assert!(should_present_weather_frame(false, true, true, false, false));
    }

    #[test]
    fn screen_glass_cat_alpha_zero_draws_zero_cat_pixels_and_half_preserves_premul() {
        let cw = 64u32;
        let ch = 64u32;
        // Solid opaque warm cream cat patch (premultiplied RGBA: r=240, g=200, b=160, a=255)
        let mut cat_rgba = vec![0u8; (cw * ch * 4) as usize];
        for y in 12..52 {
            for x in 12..52 {
                let idx = (y * cw as usize + x) * 4;
                cat_rgba[idx] = 240;
                cat_rgba[idx + 1] = 200;
                cat_rgba[idx + 2] = 160;
                cat_rgba[idx + 3] = 255;
            }
        }

        // 1) cat_alpha == 0.0 (and no fog/paws) => ZERO cat pixels drawn (no 2.28s~3.85s ghost!)
        let mut p_zero = ScreenGlassRenderParams::from_elapsed(0.10);
        p_zero.fog_alpha = 0.0;
        p_zero.paw_prints = [GlassPawPrint::default(); 2];
        p_zero.cat_rgba = Some(&cat_rgba);
        p_zero.cat_w = cw;
        p_zero.cat_h = ch;
        p_zero.cat_alpha = 0.0;
        let mut buf_zero = vec![0u8; (GLASS_CANVAS_W * GLASS_CANVAS_H * 4) as usize];
        render_screen_glass_overlay(
            &mut buf_zero,
            GLASS_CANVAS_W as usize,
            GLASS_CANVAS_H as usize,
            &p_zero,
        );
        assert!(
            buf_zero.iter().all(|&b| b == 0),
            "cat_alpha == 0.0 must draw zero cat pixels"
        );

        // 2) cat_alpha == 1.0 vs cat_alpha == 0.5 => premultiplied invariant holds and luminance scales by ~0.5
        let mut p_full = p_zero;
        p_full.cat_alpha = 1.0;
        p_full.cat_offset_y = 0.0;
        p_full.cat_scale = 1.0;
        p_full.cat_tilt_deg = 0.0;
        let mut buf_full = vec![0u8; (GLASS_CANVAS_W * GLASS_CANVAS_H * 4) as usize];
        render_screen_glass_overlay(
            &mut buf_full,
            GLASS_CANVAS_W as usize,
            GLASS_CANVAS_H as usize,
            &p_full,
        );
        assert_premultiplied_and_non_empty("screen_glass_alpha_1_0", &buf_full);

        let mut p_half = p_full;
        p_half.cat_alpha = 0.5;
        p_half.cat_tilt_deg = -6.0;
        p_half.cat_offset_y = 18.0;
        p_half.cat_scale = 0.92;
        let mut buf_half = vec![0u8; (GLASS_CANVAS_W * GLASS_CANVAS_H * 4) as usize];
        render_screen_glass_overlay(
            &mut buf_half,
            GLASS_CANVAS_W as usize,
            GLASS_CANVAS_H as usize,
            &p_half,
        );
        assert_premultiplied_and_non_empty("screen_glass_alpha_0_5", &buf_half);

        // Sample center of the shifted half-alpha patch (x = W/2, y = H/2 + 18)
        let cx = GLASS_CANVAS_W as usize / 2;
        let cy_full = GLASS_CANVAS_H as usize / 2;
        let cy_half = GLASS_CANVAS_H as usize / 2 + 18;
        let idx_f = (cy_full * GLASS_CANVAS_W as usize + cx) * 4;
        let idx_h = (cy_half * GLASS_CANVAS_W as usize + cx) * 4;
        // BGRA format: [b, g, r, a]
        assert!(buf_full[idx_f + 3] >= 250);
        assert!((buf_half[idx_h + 3] as i32 - 128).abs() <= 2);
        assert!((buf_half[idx_h + 2] as i32 - 120).abs() <= 2);
        assert!((buf_half[idx_h + 1] as i32 - 100).abs() <= 2);
        assert!((buf_half[idx_h] as i32 - 80).abs() <= 2);
        for px in buf_half.chunks_exact(4) {
            assert!(px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3]);
        }
    }
}
