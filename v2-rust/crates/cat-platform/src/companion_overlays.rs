//! 100% click-through, non-activating 2.0 companion overlays built on pure Win32
//! `UpdateLayeredWindow` + zero-dependency pure-Rust premultiplied-BGRA rasterization.
//!
//! Includes three gentle desktop companionship overlays bundled in [`CompanionOverlaySuite`]:
//! 1. [`SunbeamOverlay`] — warm slanted afternoon windowpane sunlight with floor halo and
//!    drifting golden dust motes (strictly restrained alpha so underlying code/text stays legible).
//! 2. [`ToastBubbleOverlay`] — frosted cream-white pill toast with dual-pass alpha-corrected
//!    GDI `Microsoft YaHei UI` typography and zero-redraw hold phase.
//! 3. [`DeskGiftOverlay`] — gently bobbing creamy pink-gold surprise gift box with orbiting
//!    sparkles and a radial pink-gold star burst when collected.
//!
//! Design invariants:
//! - Permanent `WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`
//!   plus `WM_NCHITTEST -> HTTRANSPARENT`: never steals focus, never intercepts mouse input.
//! - Every rendered pixel strictly maintains premultiplied BGRA order & bounds: `b <= a && g <= a && r <= a`.
//! - Strict handle teardown order in `Drop`:
//!   `SelectObject(old_obj) -> DeleteObject(HBITMAP) -> DeleteDC(mem_dc) -> ReleaseDC(screen_dc) -> DestroyWindow(hwnd)`.

use core::f32::consts::{PI, TAU};
use core::ffi::c_void;
use core::mem::size_of;
use core::ptr;

use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW, GdiFlush,
    GetDC, ReleaseDC, SelectObject, SetBkMode, SetTextColor, AC_SRC_ALPHA, AC_SRC_OVER,
    ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, CLIP_DEFAULT_PRECIS,
    DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, DT_CALCRECT, DT_CENTER, DT_END_ELLIPSIS,
    DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FF_DONTCARE, FW_MEDIUM, HBITMAP, HDC, HFONT, HGDIOBJ,
    OUT_DEFAULT_PRECIS, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, SetWindowPos, ShowWindow,
    UpdateLayeredWindow, HTTRANSPARENT, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WM_NCHITTEST, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

// ============================================================================
// Constants
// ============================================================================

/// Default initial canvas dimensions for [`SunbeamOverlay`].
pub const SUNBEAM_DEFAULT_W: u32 = 380;
pub const SUNBEAM_DEFAULT_H: u32 = 320;
/// Maximum permitted alpha byte for afternoon sunlight (`<= 66 / 255`, never obscures text).
pub const SUNBEAM_MAX_ALPHA: u8 = 66;

/// Default canvas dimensions for [`DeskGiftOverlay`] at `scale = 1.0`.
pub const DESK_GIFT_CANVAS_W: u32 = 128;
pub const DESK_GIFT_CANVAS_H: u32 = 128;
/// Default sparkle burst lifetime when a desk gift is collected (seconds).
pub const DESK_GIFT_SPARKLE_DURATION: f32 = 1.2;

/// Default toast fade-in and fade-out durations (seconds).
const TOAST_FADE_IN_SECS: f32 = 0.25;
const TOAST_FADE_OUT_SECS: f32 = 0.55;
const TOAST_DEFAULT_W: u32 = 260;
const TOAST_DEFAULT_H: u32 = 56;
const TOAST_SHADOW_MARGIN: i32 = 10;
const TOAST_PAD_X: i32 = 18;
const TOAST_PAD_Y: i32 = 10;
/// Deep warm cocoa text color (`rgb(68, 49, 40)` encoded as Win32 `0x00BBGGRR`).
const TOAST_TEXT_COLORREF: u32 = (40u32 << 16) | (49u32 << 8) | 68u32;

// ============================================================================
// Permanent click-through Win32 layered window base
// ============================================================================

/// Permanent 100% click-through, non-activating, topmost Win32 layered window
/// backed by a top-down 32bpp premultiplied-BGRA DIB section.
struct CompanionLayeredWindow {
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

impl CompanionLayeredWindow {
    fn create(width: u32, height: u32) -> windows::core::Result<Self> {
        let w = width.max(1);
        let h = height.max(1);
        let class_name = w!("CatCursorV2CompanionOverlay");
        let hinstance = unsafe { GetModuleHandleW(None)? };
        let wc = WNDCLASSW {
            lpfnWndProc: Some(companion_wnd_proc),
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
                w!("DeskMew 2.0 Companion"),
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
        win.ensure_size(w, h)?;
        Ok(win)
    }

    fn ensure_size(&mut self, width: u32, height: u32) -> windows::core::Result<bool> {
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
                biHeight: -(h as i32), // top-down row order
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

    #[inline]
    fn pixels_mut(&mut self) -> Option<&mut [u8]> {
        if self.dib_bits.is_null() || self.width == 0 || self.height == 0 {
            return None;
        }
        let len = (self.width as usize)
            .checked_mul(self.height as usize)
            .and_then(|px| px.checked_mul(4))?;
        Some(unsafe { core::slice::from_raw_parts_mut(self.dib_bits, len) })
    }

    #[inline]
    fn mem_dc(&self) -> HDC {
        self.mem_dc
    }

    fn present_at(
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

    fn hide(&mut self) {
        if self.visible && !self.hwnd.0.is_null() {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            self.visible = false;
        }
    }

    fn ensure_topmost(&self) {
        if self.visible && !self.hwnd.0.is_null() {
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
    }

    #[inline]
    fn is_visible(&self) -> bool {
        self.visible
    }

    #[inline]
    fn hwnd(&self) -> HWND {
        self.hwnd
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

impl Drop for CompanionLayeredWindow {
    fn drop(&mut self) {
        // Strict teardown order:
        // SelectObject(old_obj) -> DeleteObject(HBITMAP) -> DeleteDC(mem_dc)
        // -> ReleaseDC(screen_dc) -> DestroyWindow(hwnd).
        self.release_surface();
        if !self.hwnd.0.is_null() {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
            self.hwnd = HWND::default();
        }
    }
}

unsafe extern "system" fn companion_wnd_proc(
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
// Pure-Rust premultiplied-BGRA anti-aliased SDF primitives
// ============================================================================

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
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let denom = edge1 - edge0;
    if denom.abs() < 1.0e-6 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / denom).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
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
fn rotate_pt(x: f32, y: f32, cos_a: f32, sin_a: f32) -> (f32, f32) {
    (x * cos_a - y * sin_a, x * sin_a + y * cos_a)
}

fn sd_rounded_box(px: f32, py: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let rr = r.clamp(0.0, hx.min(hy).max(0.0));
    let qx = px.abs() - hx + rr;
    let qy = py.abs() - hy + rr;
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - rr
}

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

    /// Porter-Duff source-over blend enforcing `b <= a && g <= a && r <= a`.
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

    /// Premultiplied source-over blend with an explicit upper alpha ceiling (`max_alpha`).
    #[inline]
    fn blend_px_capped(&mut self, x: usize, y: usize, col: Rgba, coverage: f32, max_alpha: f32) {
        let sa = (col.a * coverage).clamp(0.0, 1.0);
        if sa <= 1.0 / 512.0 || max_alpha <= 1.0 / 512.0 {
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
        let mut oa = sa + da * inv;
        let mut or = sr + dr * inv;
        let mut og = sg + dg * inv;
        let mut ob = sb + db * inv;

        if oa > max_alpha && oa > 1.0e-6 {
            let k = max_alpha / oa;
            oa = max_alpha;
            or *= k;
            og *= k;
            ob *= k;
        }

        let a_u8 = float_to_u8(oa);
        self.buf[idx] = float_to_u8(ob).min(a_u8);
        self.buf[idx + 1] = float_to_u8(og).min(a_u8);
        self.buf[idx + 2] = float_to_u8(or).min(a_u8);
        self.buf[idx + 3] = a_u8;
    }

    fn fill_disc(&mut self, cx: f32, cy: f32, r: f32, col: Rgba) {
        if r <= 0.05 || col.a <= 0.002 {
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
                let cov = cov_from_sd((fx * fx + fy * fy).sqrt() - r);
                if cov > 0.0 {
                    self.blend_px(x, y, col, cov);
                }
            }
        }
    }

    fn fill_radial_glow(&mut self, cx: f32, cy: f32, r: f32, col: Rgba) {
        if r <= 0.2 || col.a <= 0.002 {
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
                    let fall = (1.0 - u) * (1.0 - u * 0.35);
                    self.blend_px(x, y, col, fall);
                }
            }
        }
    }

    fn fill_radial_glow_capped(&mut self, cx: f32, cy: f32, r: f32, col: Rgba, max_alpha: f32) {
        if r <= 0.2 || col.a <= 0.002 || max_alpha <= 0.002 {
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
                    let fall = (1.0 - u) * (1.0 - u);
                    self.blend_px_capped(x, y, col, fall, max_alpha);
                }
            }
        }
    }

    fn fill_soft_ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, col: Rgba) {
        if rx <= 0.5 || ry <= 0.5 || col.a <= 0.002 {
            return;
        }
        let Some((x0, y0, x1, y1)) =
            clamp_bbox(self.w, self.h, cx - rx - 1.0, cy - ry - 1.0, cx + rx + 1.0, cy + ry + 1.0)
        else {
            return;
        };
        for y in y0..y1 {
            let ny = (y as f32 + 0.5 - cy) / ry;
            for x in x0..x1 {
                let nx = (x as f32 + 0.5 - cx) / rx;
                let u = (nx * nx + ny * ny).sqrt();
                if u < 1.0 {
                    let fall = (1.0 - u) * (1.0 - u * 0.25);
                    self.blend_px(x, y, col, fall);
                }
            }
        }
    }

    fn fill_ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, rot_rad: f32, col: Rgba) {
        if rx <= 0.1 || ry <= 0.1 || col.a <= 0.002 {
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
                let cov = cov_from_sd(sd_ellipse_local(lx, ly, rx, ry));
                if cov > 0.0 {
                    self.blend_px(x, y, col, cov);
                }
            }
        }
    }

    fn stroke_ring(&mut self, cx: f32, cy: f32, radius: f32, half_width: f32, col: Rgba) {
        if radius <= 0.2 || half_width <= 0.1 || col.a <= 0.002 {
            return;
        }
        let reach = radius + half_width + 2.0;
        let Some((x0, y0, x1, y1)) =
            clamp_bbox(self.w, self.h, cx - reach, cy - reach, cx + reach, cy + reach)
        else {
            return;
        };
        for y in y0..y1 {
            let fy = y as f32 + 0.5 - cy;
            for x in x0..x1 {
                let fx = x as f32 + 0.5 - cx;
                let d = ((fx * fx + fy * fy).sqrt() - radius).abs() - half_width;
                let cov = cov_from_sd(d);
                if cov > 0.0 {
                    self.blend_px(x, y, col, cov);
                }
            }
        }
    }

    fn fill_rounded_rect_vgrad(
        &mut self,
        cx: f32,
        cy: f32,
        hx: f32,
        hy: f32,
        r: f32,
        top_col: Rgba,
        bot_col: Rgba,
    ) {
        if hx <= 0.1 || hy <= 0.1 || (top_col.a <= 0.002 && bot_col.a <= 0.002) {
            return;
        }
        let Some((x0, y0, x1, y1)) = clamp_bbox(
            self.w,
            self.h,
            cx - hx - 2.0,
            cy - hy - 2.0,
            cx + hx + 2.0,
            cy + hy + 2.0,
        ) else {
            return;
        };
        let inv_h = 0.5 / hy.max(0.5);
        for y in y0..y1 {
            let fy = y as f32 + 0.5 - cy;
            let t = ((fy + hy) * inv_h).clamp(0.0, 1.0);
            let col = lerp_rgba(top_col, bot_col, t);
            for x in x0..x1 {
                let fx = x as f32 + 0.5 - cx;
                let cov = cov_from_sd(sd_rounded_box(fx, fy, hx, hy, r));
                if cov > 0.0 {
                    self.blend_px(x, y, col, cov);
                }
            }
        }
    }

    fn stroke_rounded_rect(
        &mut self,
        cx: f32,
        cy: f32,
        hx: f32,
        hy: f32,
        r: f32,
        half_width: f32,
        col: Rgba,
    ) {
        if hx <= 0.1 || hy <= 0.1 || half_width <= 0.05 || col.a <= 0.002 {
            return;
        }
        let pad = half_width + 2.0;
        let Some((x0, y0, x1, y1)) =
            clamp_bbox(self.w, self.h, cx - hx - pad, cy - hy - pad, cx + hx + pad, cy + hy + pad)
        else {
            return;
        };
        for y in y0..y1 {
            let fy = y as f32 + 0.5 - cy;
            for x in x0..x1 {
                let fx = x as f32 + 0.5 - cx;
                let d = sd_rounded_box(fx, fy, hx, hy, r).abs() - half_width;
                let cov = cov_from_sd(d);
                if cov > 0.0 {
                    self.blend_px(x, y, col, cov);
                }
            }
        }
    }

    fn fill_four_point_star(
        &mut self,
        cx: f32,
        cy: f32,
        r_outer: f32,
        r_inner: f32,
        rot_rad: f32,
        col: Rgba,
    ) {
        if r_outer <= 0.4 || col.a <= 0.002 {
            return;
        }
        let mut pts = [(0.0f32, 0.0f32); 8];
        for (i, slot) in pts.iter_mut().enumerate() {
            let a = rot_rad + (i as f32) * (PI * 0.25);
            let rad = if i % 2 == 0 { r_outer } else { r_inner };
            let (sa, ca) = a.sin_cos();
            *slot = (cx + ca * rad, cy + sa * rad);
        }
        let reach = r_outer + 2.0;
        let Some((x0, y0, x1, y1)) =
            clamp_bbox(self.w, self.h, cx - reach, cy - reach, cx + reach, cy + reach)
        else {
            return;
        };
        for y in y0..y1 {
            let py = y as f32 + 0.5;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let cov = cov_from_sd(sd_polygon(px, py, &pts));
                if cov > 0.0 {
                    self.blend_px(x, y, col, cov);
                }
            }
        }
    }
}

// ============================================================================
// Premultiplied BGRA buffer utilities (shared by Toast dual-pass GDI text)
// ============================================================================

/// Recovers true premultiplied-BGRA glyph pixels from two GDI `DrawTextW` renders:
/// `black_bgra` rendered over `#000000` and `white_bgra` rendered over `#FFFFFF`.
///
/// Since Win32 GDI clears the alpha byte to `0` on touched pixels, subtracting the
/// two backgrounds recovers exact anti-aliased alpha (`a = 255 - (white - black)`)
/// while `black_bgra` already carries `ink * alpha`, preserving both monochrome and
/// color glyph rendering without halo artifacts.
fn extract_dual_pass_text_premul(
    black_bgra: &[u8],
    white_bgra: &[u8],
    out_premul_bgra: &mut [u8],
) {
    let n = black_bgra.len().min(white_bgra.len()).min(out_premul_bgra.len()) & !3;
    let mut i = 0;
    while i < n {
        let db = (white_bgra[i] as i32 - black_bgra[i] as i32).clamp(0, 255);
        let dg = (white_bgra[i + 1] as i32 - black_bgra[i + 1] as i32).clamp(0, 255);
        let dr = (white_bgra[i + 2] as i32 - black_bgra[i + 2] as i32).clamp(0, 255);
        let diff = (db + dg + dr + 1) / 3;
        let a = (255 - diff).clamp(0, 255) as u8;
        if a == 0 {
            out_premul_bgra[i] = 0;
            out_premul_bgra[i + 1] = 0;
            out_premul_bgra[i + 2] = 0;
            out_premul_bgra[i + 3] = 0;
        } else {
            out_premul_bgra[i] = black_bgra[i].min(a);
            out_premul_bgra[i + 1] = black_bgra[i + 1].min(a);
            out_premul_bgra[i + 2] = black_bgra[i + 2].min(a);
            out_premul_bgra[i + 3] = a;
        }
        i += 4;
    }
}

/// Composites premultiplied-BGRA `src` over premultiplied-BGRA `dst` in-place,
/// strictly maintaining `b <= a && g <= a && r <= a`.
fn composite_premul_over(dst: &mut [u8], src: &[u8]) {
    let n = dst.len().min(src.len()) & !3;
    let mut i = 0;
    while i < n {
        let sa_u8 = src[i + 3];
        if sa_u8 > 0 {
            let sa = sa_u8 as f32 / 255.0;
            let inv = 1.0 - sa;
            let sb = src[i].min(sa_u8) as f32 / 255.0;
            let sg = src[i + 1].min(sa_u8) as f32 / 255.0;
            let sr = src[i + 2].min(sa_u8) as f32 / 255.0;

            let db = dst[i] as f32 / 255.0;
            let dg = dst[i + 1] as f32 / 255.0;
            let dr = dst[i + 2] as f32 / 255.0;
            let da = dst[i + 3] as f32 / 255.0;

            let oa = sa + da * inv;
            let a_u8 = float_to_u8(oa);
            dst[i] = float_to_u8(sb + db * inv).min(a_u8);
            dst[i + 1] = float_to_u8(sg + dg * inv).min(a_u8);
            dst[i + 2] = float_to_u8(sr + dr * inv).min(a_u8);
            dst[i + 3] = a_u8;
        }
        i += 4;
    }
}

/// Scales a premultiplied-BGRA image by `fade` in `[0.0, 1.0]` into `dst`,
/// strictly maintaining `b <= a && g <= a && r <= a`.
fn scale_premul_bgra(src: &[u8], dst: &mut [u8], fade: f32) {
    let n = src.len().min(dst.len()) & !3;
    let f = if fade.is_finite() {
        fade.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if f <= 0.001 {
        dst[..n].fill(0);
        return;
    }
    if f >= 0.999 {
        dst[..n].copy_from_slice(&src[..n]);
        return;
    }
    let mut i = 0;
    while i < n {
        let a = ((src[i + 3] as f32 * f).round() as u32).min(255) as u8;
        if a == 0 {
            dst[i] = 0;
            dst[i + 1] = 0;
            dst[i + 2] = 0;
            dst[i + 3] = 0;
        } else {
            dst[i] = ((src[i] as f32 * f).round() as u32).min(a as u32) as u8;
            dst[i + 1] = ((src[i + 1] as f32 * f).round() as u32).min(a as u32) as u8;
            dst[i + 2] = ((src[i + 2] as f32 * f).round() as u32).min(a as u32) as u8;
            dst[i + 3] = a;
        }
        i += 4;
    }
}

/// Scales a premultiplied-BGRA buffer in-place by `fade` in `[0.0, 1.0]`,
/// strictly maintaining `b <= a && g <= a && r <= a`.
fn scale_premul_bgra_in_place(buf: &mut [u8], fade: f32) {
    let n = buf.len() & !3;
    let f = if fade.is_finite() {
        fade.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if f <= 0.001 {
        buf[..n].fill(0);
        return;
    }
    if f >= 0.999 {
        return;
    }
    let mut i = 0;
    while i < n {
        let a = ((buf[i + 3] as f32 * f).round() as u32).min(255) as u8;
        if a == 0 {
            buf[i] = 0;
            buf[i + 1] = 0;
            buf[i + 2] = 0;
            buf[i + 3] = 0;
        } else {
            buf[i] = ((buf[i] as f32 * f).round() as u32).min(a as u32) as u8;
            buf[i + 1] = ((buf[i + 1] as f32 * f).round() as u32).min(a as u32) as u8;
            buf[i + 2] = ((buf[i + 2] as f32 * f).round() as u32).min(a as u32) as u8;
            buf[i + 3] = a;
        }
        i += 4;
    }
}

// ============================================================================
// 1. Afternoon Sunbeam Overlay (`SunbeamOverlay`)
// ============================================================================

/// Plain screen-space rendering parameters for [`SunbeamOverlay`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SunbeamRenderParams {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub fade_01: f32,
    pub dust_phase: f32,
}

/// Pure CPU premultiplied-BGRA rasterizer for the afternoon sunlight overlay.
///
/// Renders 3 soft slanted windowpane sunbeams from upper-left to lower-right,
/// a warm elliptical floor/corner glow, and 7 slowly drifting golden dust motes.
/// Alpha is strictly restrained (`<= 66 / 255` at full fade) so underlying text
/// and code remain effortlessly readable.
pub fn render_sunbeam_overlay(
    buf: &mut [u8],
    w: usize,
    h: usize,
    fade_01: f32,
    dust_phase: f32,
) {
    let Some(mut canvas) = Canvas::new(buf, w, h) else {
        return;
    };
    canvas.clear();

    let fade = if fade_01.is_finite() {
        fade_01.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if fade <= 0.001 {
        return;
    }
    let phase = if dust_phase.is_finite() {
        dust_phase
    } else {
        0.0
    };

    let inv_w = 1.0 / w as f32;
    let inv_h = 1.0 / h as f32;

    // Warm sunlit golden-cream palette: rgb(255, 241, 206), gently warming near the desk floor.
    const BEAM_R: f32 = 255.0 / 255.0;
    const BEAM_G: f32 = 241.0 / 255.0;
    const BEAM_B: f32 = 206.0 / 255.0;
    const FLOOR_R: f32 = 255.0 / 255.0;
    const FLOOR_G: f32 = 235.0 / 255.0;
    const FLOOR_B: f32 = 192.0 / 255.0;

    // Unit slant vector from upper-left toward lower-right (~35 deg from vertical).
    const DIR_X: f32 = 0.58;
    const DIR_Y: f32 = 0.8146;

    // Base sunbeams + floor halo peak around ~54/255; dust motes may gently peak up to SUNBEAM_MAX_ALPHA.
    let beam_peak_a = (54.0 / 255.0) * fade;
    let max_a_f = (SUNBEAM_MAX_ALPHA as f32 / 255.0) * fade;

    for y in 0..h {
        let v = (y as f32 + 0.5) * inv_h;
        let edge_v = smoothstep(0.0, 0.06, v) * smoothstep(1.0, 0.84, v);
        if edge_v <= 0.001 {
            continue;
        }
        let dy_floor = (v - 0.80) / 0.15;
        let dy_floor2 = dy_floor * dy_floor;

        for x in 0..w {
            let u = (x as f32 + 0.5) * inv_w;
            let edge_u = smoothstep(0.0, 0.06, u) * smoothstep(1.0, 0.82, u);
            let edge_mask = edge_u * edge_v;
            if edge_mask <= 0.001 {
                continue;
            }

            let t = u * DIR_X + v * DIR_Y;
            let s = u * DIR_Y - v * DIR_X;

            // Three slanted windowpane shafts separated by subtle mullion shadow gaps.
            let hw0 = 0.135 + 0.052 * t;
            let shaft0 = smoothstep(hw0, hw0 * 0.24, (s - 0.02).abs());

            let hw1 = 0.095 + 0.042 * t;
            let shaft1 = smoothstep(hw1, hw1 * 0.26, (s - 0.28).abs()) * 0.78;

            let hw2 = 0.080 + 0.034 * t;
            let shaft2 = smoothstep(hw2, hw2 * 0.28, (s + 0.20).abs()) * 0.58;

            let shafts = (shaft0 + shaft1 + shaft2).min(1.05);
            let long_env = smoothstep(0.0, 0.14, t) * smoothstep(1.22, 0.26, t);
            let beam_val = shafts * long_env * edge_mask;

            let dx_floor = (u - 0.58) / 0.34;
            let r2 = dx_floor * dx_floor + dy_floor2;
            let floor_val = if r2 < 1.0 {
                let d = 1.0 - r2;
                d * d * 0.82 * edge_mask
            } else {
                0.0
            };

            let combined = (beam_val * 0.82 + floor_val * 0.52).min(1.0);
            if combined <= 0.002 {
                continue;
            }

            let warm_mix = (floor_val * 0.8).clamp(0.0, 1.0);
            let r = lerp(BEAM_R, FLOOR_R, warm_mix);
            let g = lerp(BEAM_G, FLOOR_G, warm_mix);
            let b = lerp(BEAM_B, FLOOR_B, warm_mix);

            let alpha = (combined * beam_peak_a).min(max_a_f);
            let a_u8 = float_to_u8(alpha);
            if a_u8 > 0 {
                let idx = (y * w + x) * 4;
                canvas.buf[idx] = float_to_u8(b * alpha).min(a_u8);
                canvas.buf[idx + 1] = float_to_u8(g * alpha).min(a_u8);
                canvas.buf[idx + 2] = float_to_u8(r * alpha).min(a_u8);
                canvas.buf[idx + 3] = a_u8;
            }
        }
    }

    // 7 slowly drifting golden dust motes illuminated inside the sunbeams.
    const MOTES: [(f32, f32, f32, f32, f32); 7] = [
        // (base_u, base_v, radius_scale, drift_freq, phase_offset)
        (0.24, 0.25, 0.95, 0.85, 0.4),
        (0.37, 0.33, 1.15, 0.72, 1.5),
        (0.51, 0.42, 0.90, 0.95, 2.7),
        (0.33, 0.50, 1.05, 0.68, 3.8),
        (0.57, 0.58, 1.20, 0.80, 4.9),
        (0.44, 0.68, 0.88, 0.90, 5.7),
        (0.63, 0.73, 1.08, 0.76, 6.4),
    ];

    let wf = w as f32;
    let hf = h as f32;
    let min_dim = wf.min(hf);
    let dust_halo_col = Rgba::from_u8(255, 244, 210, 40);
    let dust_core_col = Rgba::from_u8(255, 250, 228, 60);

    for &(bu, bv, r_sc, freq, off) in &MOTES {
        let u = bu + (phase * freq + off).sin() * 0.032;
        let v = bv + (phase * (freq * 0.78) + off * 1.37).cos() * 0.026;
        let mx = u * wf;
        let my = v * hf;
        let twinkle = 0.55 + 0.45 * (phase * 1.35 + off * 2.1).sin();

        let halo_r = (min_dim * 0.017 * r_sc).clamp(2.4, 7.0);
        let core_r = (halo_r * 0.42).clamp(1.1, 2.8);

        canvas.fill_radial_glow_capped(
            mx,
            my,
            halo_r,
            dust_halo_col.with_alpha_mul(fade * twinkle),
            max_a_f,
        );
        canvas.fill_radial_glow_capped(
            mx,
            my,
            core_r,
            dust_core_col.with_alpha_mul(fade * twinkle),
            max_a_f,
        );
    }
}

/// Afternoon sunlight click-through overlay with static-frame deduplication.
pub struct SunbeamOverlay {
    win: CompanionLayeredWindow,
    last_key: Option<(i32, i32, u32, u32, i32, i64)>,
}

impl SunbeamOverlay {
    /// Creates a new hidden afternoon sunlight overlay window.
    pub fn new() -> windows::core::Result<Self> {
        Ok(Self {
            win: CompanionLayeredWindow::create(SUNBEAM_DEFAULT_W, SUNBEAM_DEFAULT_H)?,
            last_key: None,
        })
    }

    /// Updates and presents the sunbeam overlay. Automatically hides when `fade_01 <= 0.01`,
    /// and skips both rasterization and `UpdateLayeredWindow` when quantized parameters are unchanged.
    pub fn update(&mut self, params: &SunbeamRenderParams) -> windows::core::Result<()> {
        if !params.fade_01.is_finite()
            || params.fade_01 <= 0.01
            || params.width < 16
            || params.height < 16
        {
            self.hide();
            return Ok(());
        }

        let fade_q = (params.fade_01.clamp(0.0, 1.0) * 100.0).round() as i32;
        let phase_q = if params.dust_phase.is_finite() {
            (params.dust_phase / 0.08).round() as i64
        } else {
            0
        };
        let key = (params.x, params.y, params.width, params.height, fade_q, phase_q);

        if self.win.is_visible() && self.last_key == Some(key) {
            return Ok(());
        }

        self.win.ensure_size(params.width, params.height)?;
        if let Some(pixels) = self.win.pixels_mut() {
            render_sunbeam_overlay(
                pixels,
                params.width as usize,
                params.height as usize,
                params.fade_01,
                params.dust_phase,
            );
        }
        self.win.present_at(params.x, params.y, 255)?;
        self.last_key = Some(key);
        Ok(())
    }

    /// Hides the sunbeam overlay immediately (`SW_HIDE`, 0 CPU).
    pub fn hide(&mut self) {
        self.win.hide();
        self.last_key = None;
    }

    #[inline]
    pub fn is_visible(&self) -> bool {
        self.win.is_visible()
    }

    #[inline]
    pub fn hwnd(&self) -> HWND {
        self.win.hwnd()
    }

    pub fn ensure_topmost(&self) {
        self.win.ensure_topmost();
    }
}

// ============================================================================
// 2. Gentle Toast Bubble Overlay (`ToastBubbleOverlay`)
// ============================================================================

/// Pure CPU premultiplied-BGRA rasterizer for the frosted warm-cream toast pill background.
///
/// Draws a soft cocoa drop shadow, rounded warm-cream capsule (`rgb(255, 252, 246)`),
/// subtle sandstone hairline border, and delicate upper glass sheen, scaled by `alpha_mul`.
pub fn render_toast_capsule_bg(buf: &mut [u8], w: usize, h: usize, alpha_mul: f32) {
    let Some(mut canvas) = Canvas::new(buf, w, h) else {
        return;
    };
    canvas.clear();

    let a_mul = if alpha_mul.is_finite() {
        alpha_mul.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if a_mul <= 0.001 {
        return;
    }

    let wf = w as f32;
    let hf = h as f32;
    let margin = (TOAST_SHADOW_MARGIN as f32)
        .min(wf * 0.22)
        .min(hf * 0.24)
        .max(2.0);
    let cx = wf * 0.5;
    let cy = hf * 0.5 - 1.0;
    let hx = (wf * 0.5 - margin).max(4.0);
    let hy = (hf * 0.5 - margin).max(4.0);
    let radius = hy;

    // 1) Soft layered warm cocoa drop shadow underneath the pill.
    let shadow_cx = cx;
    let shadow_cy = cy + 2.4;
    let shadow_spread = (margin * 0.85).clamp(2.0, 8.5);
    let shadow_col = Rgba::from_u8(68, 50, 40, 30);
    if let Some((x0, y0, x1, y1)) = clamp_bbox(
        w,
        h,
        shadow_cx - hx - shadow_spread - 1.0,
        shadow_cy - hy - shadow_spread - 1.0,
        shadow_cx + hx + shadow_spread + 1.0,
        shadow_cy + hy + shadow_spread + 1.0,
    ) {
        for y in y0..y1 {
            let fy = y as f32 + 0.5 - shadow_cy;
            for x in x0..x1 {
                let fx = x as f32 + 0.5 - shadow_cx;
                let sd = sd_rounded_box(fx, fy, hx, hy, radius);
                if sd < shadow_spread {
                    let t = ((shadow_spread - sd.max(0.0)) / shadow_spread).clamp(0.0, 1.0);
                    let fall = t * t * (3.0 - 2.0 * t);
                    if fall > 0.002 {
                        canvas.blend_px(x, y, shadow_col, fall);
                    }
                }
            }
        }
    }

    // 2) Frosted warm cream-white capsule fill: rgb(255, 252, 246) -> rgb(252, 246, 236).
    let fill_top = Rgba::from_u8(255, 252, 246, 244);
    let fill_bot = Rgba::from_u8(251, 245, 235, 242);
    canvas.fill_rounded_rect_vgrad(cx, cy, hx, hy, radius, fill_top, fill_bot);

    // 3) Subtle upper inner highlight rim for crisp frosted-glass finish.
    let sheen_col = Rgba::from_u8(255, 255, 255, 110);
    if let Some((x0, y0, x1, y1)) =
        clamp_bbox(w, h, cx - hx - 1.0, cy - hy - 1.0, cx + hx + 1.0, cy + 1.0)
    {
        for y in y0..y1 {
            let fy = y as f32 + 0.5 - cy;
            if fy > 0.0 {
                continue;
            }
            let top_weight = (-fy / hy.max(1.0)).clamp(0.0, 1.0);
            for x in x0..x1 {
                let fx = x as f32 + 0.5 - cx;
                let sd = sd_rounded_box(fx, fy, (hx - 1.0).max(1.0), (hy - 1.0).max(1.0), (radius - 1.0).max(0.0));
                let ring = cov_from_sd(sd.abs() - 0.55);
                if ring > 0.0 {
                    canvas.blend_px(x, y, sheen_col, ring * top_weight);
                }
            }
        }
    }

    // 4) Warm hairline border around capsule perimeter.
    let border_col = Rgba::from_u8(232, 218, 200, 224);
    canvas.stroke_rounded_rect(cx, cy, hx, hy, radius, 0.65, border_col);

    // 5) Scale the unified capsule group by `a_mul` so fade-in/out never bleeds shadow through fill.
    if a_mul < 0.999 {
        scale_premul_bgra_in_place(canvas.buf, a_mul);
    }
}

/// Gentle 4-second fading toast notification overlay with zero-redraw hold phase.
pub struct ToastBubbleOverlay {
    win: CompanionLayeredWindow,
    hfont: HFONT,
    base_bgra: Vec<u8>,
    win_x: i32,
    win_y: i32,
    elapsed: f32,
    total_duration: f32,
    active: bool,
    last_presented_fade_q: Option<u8>,
    last_presented_y: Option<i32>,
}

impl ToastBubbleOverlay {
    /// Creates a hidden toast overlay and caches its `Microsoft YaHei UI` GDI font handle.
    pub fn new() -> windows::core::Result<Self> {
        let win = CompanionLayeredWindow::create(TOAST_DEFAULT_W, TOAST_DEFAULT_H)?;
        let hfont = unsafe {
            CreateFontW(
                -15,
                0,
                0,
                0,
                FW_MEDIUM.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET.0 as u32,
                OUT_DEFAULT_PRECIS.0 as u32,
                CLIP_DEFAULT_PRECIS.0 as u32,
                ANTIALIASED_QUALITY.0 as u32,
                (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
                w!("Microsoft YaHei UI"),
            )
        };
        Ok(Self {
            win,
            hfont,
            base_bgra: Vec::new(),
            win_x: 0,
            win_y: 0,
            elapsed: 0.0,
            total_duration: 4.0,
            active: false,
            last_presented_fade_q: None,
            last_presented_y: None,
        })
    }

    /// Displays a gentle pill toast anchored near `(anchor_x, anchor_y)`, clamped inside
    /// `work_area = (left, top, right, bottom)`, lasting `duration_secs` (default ~4.0s).
    pub fn show_message(
        &mut self,
        text: &str,
        anchor_x: i32,
        anchor_y: i32,
        work_area: (i32, i32, i32, i32),
        duration_secs: f32,
    ) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            self.hide();
            return;
        }

        let mut utf16: Vec<u16> = trimmed.encode_utf16().collect();
        if utf16.is_empty() {
            self.hide();
            return;
        }

        let (wa_left, wa_top, wa_right, wa_bottom) = work_area;
        let work_w = (wa_right - wa_left).max(160);
        let max_capsule_w = (work_w - 24).clamp(140, 440);

        // 1) Measure single-line text extents with the cached GDI font.
        let (text_w, text_h) = self.measure_text_utf16(&mut utf16);
        let capsule_w = (text_w + TOAST_PAD_X * 2).clamp(96, max_capsule_w);
        let capsule_h = (text_h + TOAST_PAD_Y * 2).clamp(36, 48);
        let canvas_w = (capsule_w + TOAST_SHADOW_MARGIN * 2).max(32) as u32;
        let canvas_h = (capsule_h + TOAST_SHADOW_MARGIN * 2).max(32) as u32;

        if self.win.ensure_size(canvas_w, canvas_h).is_err() {
            self.hide();
            return;
        }

        let total_bytes = (canvas_w as usize) * (canvas_h as usize) * 4;

        // 2) Dual-pass black/white GDI DrawTextW to recover true anti-aliased glyph alpha.
        let text_rc = RECT {
            left: TOAST_SHADOW_MARGIN + TOAST_PAD_X - 2,
            top: TOAST_SHADOW_MARGIN - 1,
            right: (canvas_w as i32) - TOAST_SHADOW_MARGIN - TOAST_PAD_X + 2,
            bottom: (canvas_h as i32) - TOAST_SHADOW_MARGIN - 1,
        };
        let mut text_premul = vec![0u8; total_bytes];
        self.rasterize_dual_pass_text(&mut utf16, text_rc, &mut text_premul);

        // 3) Bake full-opacity capsule background + alpha-corrected text into `self.base_bgra`.
        self.base_bgra.resize(total_bytes, 0);
        render_toast_capsule_bg(&mut self.base_bgra, canvas_w as usize, canvas_h as usize, 1.0);
        composite_premul_over(&mut self.base_bgra, &text_premul);

        // 4) Place slightly above anchor (flipping below if too close to top) and clamp to work area.
        let ideal_x = anchor_x - (canvas_w as i32) / 2;
        let mut ideal_y = anchor_y - (canvas_h as i32) - 10;
        if ideal_y < wa_top + 8 {
            ideal_y = anchor_y + 14;
        }
        let min_x = wa_left + 8;
        let max_x = (wa_right - canvas_w as i32 - 8).max(min_x);
        let min_y = wa_top + 8;
        let max_y = (wa_bottom - canvas_h as i32 - 8).max(min_y);

        self.win_x = ideal_x.clamp(min_x, max_x);
        self.win_y = ideal_y.clamp(min_y, max_y);
        self.elapsed = 0.0;
        self.total_duration = if duration_secs.is_finite() {
            duration_secs.max(0.4)
        } else {
            4.0
        };
        self.active = true;
        self.last_presented_fade_q = None;
        self.last_presented_y = None;

        // Present initial gentle fade-in frame immediately so `is_visible()` becomes true cleanly.
        let _ = self.present_for_fade(0.04, 6);
    }

    /// Advances the fade-in (`0.25s`) -> hold (0 redraws!) -> fade-out (`0.55s`) timeline.
    pub fn tick(&mut self, dt: f32) -> windows::core::Result<()> {
        if !self.active {
            return Ok(());
        }
        let step = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
        self.elapsed += step;

        if self.elapsed >= self.total_duration {
            self.hide();
            return Ok(());
        }

        let fade_in = TOAST_FADE_IN_SECS.min(self.total_duration * 0.30);
        let fade_out = TOAST_FADE_OUT_SECS.min(self.total_duration * 0.55);
        let hold_end = (self.total_duration - fade_out).max(fade_in);

        let (fade, y_off) = if self.elapsed < fade_in && fade_in > 1.0e-4 {
            let u = (self.elapsed / fade_in).clamp(0.0, 1.0);
            let eased = 1.0 - (1.0 - u) * (1.0 - u) * (1.0 - u);
            (eased, ((1.0 - eased) * 6.0).round() as i32)
        } else if self.elapsed <= hold_end {
            (1.0, 0)
        } else {
            let u = ((self.elapsed - hold_end) / fade_out.max(1.0e-4)).clamp(0.0, 1.0);
            let eased = (1.0 - u) * (1.0 - u);
            (eased, -(u * 4.0).round() as i32)
        };

        if fade <= 0.004 {
            self.hide();
            return Ok(());
        }

        self.present_for_fade(fade, y_off)
    }

    /// Hides the toast bubble immediately and clears active animation state.
    pub fn hide(&mut self) {
        self.active = false;
        self.elapsed = 0.0;
        self.last_presented_fade_q = None;
        self.last_presented_y = None;
        self.win.hide();
    }

    #[inline]
    pub fn is_visible(&self) -> bool {
        self.active && self.win.is_visible()
    }

    #[inline]
    pub fn hwnd(&self) -> HWND {
        self.win.hwnd()
    }

    pub fn ensure_topmost(&self) {
        self.win.ensure_topmost();
    }

    fn present_for_fade(&mut self, fade: f32, y_off: i32) -> windows::core::Result<()> {
        let fade_q = (fade.clamp(0.0, 1.0) * 255.0).round() as u8;
        let cur_y = self.win_y + y_off;
        // Zero-redraw hold phase: once full-opacity hold frame is presented, skip all work.
        if self.win.is_visible()
            && self.last_presented_fade_q == Some(fade_q)
            && self.last_presented_y == Some(cur_y)
        {
            return Ok(());
        }

        if let Some(pixels) = self.win.pixels_mut() {
            scale_premul_bgra(&self.base_bgra, pixels, fade);
        }
        self.win.present_at(self.win_x, cur_y, 255)?;
        self.last_presented_fade_q = Some(fade_q);
        self.last_presented_y = Some(cur_y);
        Ok(())
    }

    fn measure_text_utf16(&self, utf16: &mut [u16]) -> (i32, i32) {
        let mem_dc = self.win.mem_dc();
        if mem_dc.0.is_null() {
            return (180, 20);
        }
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        unsafe {
            let old_font = if !self.hfont.0.is_null() {
                SelectObject(mem_dc, HGDIOBJ(self.hfont.0))
            } else {
                HGDIOBJ::default()
            };
            let _ = DrawTextW(
                mem_dc,
                utf16,
                &mut rc,
                DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
            );
            if !old_font.0.is_null() {
                let _ = SelectObject(mem_dc, old_font);
            }
        }
        ((rc.right - rc.left).max(24), (rc.bottom - rc.top).max(16))
    }

    fn rasterize_dual_pass_text(
        &mut self,
        utf16: &mut [u16],
        text_rc: RECT,
        out_premul_bgra: &mut [u8],
    ) {
        let mem_dc = self.win.mem_dc();
        if mem_dc.0.is_null() {
            return;
        }
        let flags = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS;

        // Pass A: draw on solid black (0x00) background.
        if let Some(pixels) = self.win.pixels_mut() {
            pixels.fill(0x00);
        } else {
            return;
        }

        let old_font = unsafe {
            let old = if !self.hfont.0.is_null() {
                SelectObject(mem_dc, HGDIOBJ(self.hfont.0))
            } else {
                HGDIOBJ::default()
            };
            let _ = SetBkMode(mem_dc, TRANSPARENT);
            let _ = SetTextColor(mem_dc, COLORREF(TOAST_TEXT_COLORREF));
            let mut rc_black = text_rc;
            let _ = DrawTextW(mem_dc, utf16, &mut rc_black, flags);
            let _ = GdiFlush();
            old
        };

        let pass_black = match self.win.pixels_mut() {
            Some(pixels) => pixels.to_vec(),
            None => {
                if !old_font.0.is_null() {
                    unsafe {
                        let _ = SelectObject(mem_dc, old_font);
                    }
                }
                return;
            }
        };

        // Pass B: draw identical text on solid white (0xFF) background.
        if let Some(pixels) = self.win.pixels_mut() {
            pixels.fill(0xFF);
        }
        unsafe {
            let mut rc_white = text_rc;
            let _ = DrawTextW(mem_dc, utf16, &mut rc_white, flags);
            let _ = GdiFlush();
            if !old_font.0.is_null() {
                let _ = SelectObject(mem_dc, old_font);
            }
        }

        if let Some(pass_white) = self.win.pixels_mut() {
            extract_dual_pass_text_premul(&pass_black, pass_white, out_premul_bgra);
        }
    }
}

impl Drop for ToastBubbleOverlay {
    fn drop(&mut self) {
        // `self.hfont` is always unselected immediately after measure/draw; release it safely here.
        if !self.hfont.0.is_null() {
            unsafe {
                let _ = DeleteObject(HGDIOBJ(self.hfont.0));
            }
            self.hfont = HFONT::default();
        }
    }
}

// ============================================================================
// 3. Desk Surprise Gift Box / Sparkle Overlay (`DeskGiftOverlay`)
// ============================================================================

/// Plain screen-space rendering parameters for [`DeskGiftOverlay`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DeskGiftRenderParams {
    pub center_x: i32,
    pub center_y: i32,
    pub scale: f32,
    pub age_secs: f32,
    pub collected: bool,
    pub sparkle_secs: f32,
}

/// Pure CPU premultiplied-BGRA rasterizer for the desktop surprise gift box and
/// collected pink-gold sparkle burst.
///
/// - Idle (`!collected`): gently floating (`sin(age * 2.6)`) creamy pink-gold gift box
///   with warm gold ribbon bow, soft breathing aura, and 3 orbiting 4-point sparkles.
/// - Collected (`collected == true`, `sparkle_secs: 1.2 -> 0.0`): soft radial burst of
///   fading pink-gold stars and pearl dots.
/// - Strictly guarantees `b <= a && g <= a && r <= a` on every pixel.
pub fn render_desk_gift_overlay(
    buf: &mut [u8],
    w: usize,
    h: usize,
    scale: f32,
    age_secs: f32,
    collected: bool,
    sparkle_secs: f32,
) {
    let Some(mut canvas) = Canvas::new(buf, w, h) else {
        return;
    };
    canvas.clear();

    let s = if scale.is_finite() {
        scale.clamp(0.35, 2.2)
    } else {
        1.0
    };
    let age = if age_secs.is_finite() {
        age_secs.max(0.0)
    } else {
        0.0
    };
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let fit = w.min(h) as f32 / 128.0;
    let unit = s.min(fit);

    if collected {
        if !sparkle_secs.is_finite() || sparkle_secs <= 0.01 {
            return;
        }
        let p = 1.0 - (sparkle_secs / DESK_GIFT_SPARKLE_DURATION).clamp(0.0, 1.0);
        let fade = (1.0 - p).powf(1.45);
        if fade <= 0.005 {
            return;
        }

        // Soft expanding pink-gold aura flash & halo ring right after collection.
        if p < 0.65 {
            let flash_t = 1.0 - (p / 0.65);
            canvas.fill_radial_glow(
                cx,
                cy,
                (26.0 + 24.0 * p) * unit,
                Rgba::from_u8(255, 232, 198, 92).with_alpha_mul(flash_t * flash_t),
            );
            canvas.stroke_ring(
                cx,
                cy,
                (14.0 + 34.0 * p) * unit,
                (2.2 * flash_t).max(0.6) * unit,
                Rgba::from_u8(255, 212, 224, 130).with_alpha_mul(flash_t * flash_t),
            );
        }

        // 10 radial pink-gold stars and pearl dots softly dispersing outward.
        let ease_out = 1.0 - (1.0 - p).powi(3);
        const PALETTE: [(u8, u8, u8); 4] = [
            (255, 218, 126), // warm champagne gold
            (255, 188, 210), // creamy sakura pink
            (255, 246, 216), // sunlit ivory
            (255, 204, 162), // soft peach gold
        ];

        for i in 0..10usize {
            let fi = i as f32;
            let angle = fi * (TAU / 10.0) + 0.28 + (i % 2) as f32 * 0.14;
            let dist_max = (32.0 + ((i * 7) % 5) as f32 * 4.5) * unit;
            let dist = (6.0 * unit) + dist_max * ease_out;
            let px = cx + angle.cos() * dist;
            let py = cy + angle.sin() * dist + (9.0 * p * p - 4.0 * p) * unit;

            let (cr, cg, cb) = PALETTE[i % PALETTE.len()];
            let star_col = Rgba::from_u8(cr, cg, cb, 238).with_alpha_mul(fade);
            let glow_col = Rgba::from_u8(cr, cg, cb, 88).with_alpha_mul(fade);

            if i % 2 == 0 {
                let r_out = (7.8 - 2.6 * p) * unit;
                let r_in = r_out * 0.34;
                let spin = angle + p * 1.45;
                canvas.fill_radial_glow(px, py, r_out * 1.55, glow_col);
                canvas.fill_four_point_star(px, py, r_out, r_in, spin, star_col);
            } else {
                let dot_r = (3.1 - 1.1 * p).max(1.0) * unit;
                canvas.fill_radial_glow(px, py, dot_r * 2.2, glow_col);
                canvas.fill_disc(px, py, dot_r, star_col);
            }
        }
        return;
    }

    // Idle uncollected state: gentle vertical breathing float.
    let bob_sin = (age * 2.6).sin();
    let bob_y = bob_sin * 4.2 * unit;
    let glow_pulse = 0.78 + 0.22 * (age * 2.6).cos();
    let box_cy = cy + bob_y + 4.0 * unit;

    // 1) Soft floating contact shadow underneath the gift box.
    let shadow_scale = 1.0 - bob_sin * 0.08;
    canvas.fill_soft_ellipse(
        cx,
        cy + 27.0 * unit,
        19.0 * unit * shadow_scale,
        5.5 * unit * shadow_scale,
        Rgba::from_u8(96, 68, 60, 42),
    );

    // 2) Warm creamy pink-gold breathing aura behind the gift box.
    canvas.fill_radial_glow(
        cx,
        box_cy - 2.0 * unit,
        44.0 * unit,
        Rgba::from_u8(255, 214, 224, 54).with_alpha_mul(glow_pulse),
    );
    canvas.fill_radial_glow(
        cx,
        box_cy - 3.0 * unit,
        28.0 * unit,
        Rgba::from_u8(255, 240, 200, 74).with_alpha_mul(glow_pulse),
    );

    // 3) Gift box body (creamy blush pink with gentle vertical shading & rose-gold rim).
    let body_hx = 17.0 * unit;
    let body_hy = 13.0 * unit;
    let body_r = 4.2 * unit;
    canvas.fill_rounded_rect_vgrad(
        cx,
        box_cy,
        body_hx,
        body_hy,
        body_r,
        Rgba::from_u8(255, 234, 238, 252),
        Rgba::from_u8(247, 210, 220, 252),
    );

    // Horizontal & vertical warm champagne-gold ribbons across box body.
    canvas.fill_rounded_rect_vgrad(
        cx,
        box_cy + 0.5 * unit,
        body_hx - 0.5 * unit,
        2.6 * unit,
        1.0 * unit,
        Rgba::from_u8(249, 212, 126, 252),
        Rgba::from_u8(230, 178, 86, 252),
    );
    canvas.fill_rounded_rect_vgrad(
        cx,
        box_cy,
        3.2 * unit,
        body_hy - 0.4 * unit,
        1.0 * unit,
        Rgba::from_u8(255, 228, 152, 255),
        Rgba::from_u8(234, 182, 88, 255),
    );
    canvas.stroke_rounded_rect(
        cx,
        box_cy,
        body_hx,
        body_hy,
        body_r,
        0.75 * unit,
        Rgba::from_u8(222, 168, 172, 232),
    );

    // Delicate underside shadow right below the lid.
    let lid_cy = box_cy - body_hy - 1.5 * unit;
    canvas.fill_rounded_rect_vgrad(
        cx,
        lid_cy + 4.8 * unit,
        body_hx - 1.0 * unit,
        1.8 * unit,
        0.9 * unit,
        Rgba::from_u8(192, 134, 144, 72),
        Rgba::from_u8(192, 134, 144, 0),
    );

    // 4) Gift box lid (ivory-blush top with matching gold ribbon center).
    let lid_hx = 19.2 * unit;
    let lid_hy = 4.8 * unit;
    let lid_r = 2.8 * unit;
    canvas.fill_rounded_rect_vgrad(
        cx,
        lid_cy,
        lid_hx,
        lid_hy,
        lid_r,
        Rgba::from_u8(255, 245, 246, 255),
        Rgba::from_u8(252, 226, 232, 255),
    );
    canvas.fill_rounded_rect_vgrad(
        cx,
        lid_cy,
        3.5 * unit,
        lid_hy - 0.3 * unit,
        1.0 * unit,
        Rgba::from_u8(255, 234, 164, 255),
        Rgba::from_u8(238, 188, 96, 255),
    );
    canvas.stroke_rounded_rect(
        cx,
        lid_cy,
        lid_hx,
        lid_hy,
        lid_r,
        0.75 * unit,
        Rgba::from_u8(222, 168, 172, 232),
    );

    // 5) Warm gold ribbon bow on top of the lid.
    let bow_cy = lid_cy - lid_hy - 2.6 * unit;
    let bow_gold = Rgba::from_u8(246, 198, 106, 255);
    let bow_inner = Rgba::from_u8(218, 162, 72, 220);
    let bow_sheen = Rgba::from_u8(255, 240, 188, 225);

    // Left & right ribbon loops
    canvas.fill_ellipse(cx - 6.4 * unit, bow_cy, 7.0 * unit, 4.1 * unit, -0.44, bow_gold);
    canvas.fill_ellipse(cx - 6.2 * unit, bow_cy + 0.4 * unit, 3.6 * unit, 1.8 * unit, -0.44, bow_inner);
    canvas.fill_ellipse(cx - 7.0 * unit, bow_cy - 1.2 * unit, 3.6 * unit, 1.2 * unit, -0.44, bow_sheen);

    canvas.fill_ellipse(cx + 6.4 * unit, bow_cy, 7.0 * unit, 4.1 * unit, 0.44, bow_gold);
    canvas.fill_ellipse(cx + 6.2 * unit, bow_cy + 0.4 * unit, 3.6 * unit, 1.8 * unit, 0.44, bow_inner);
    canvas.fill_ellipse(cx + 7.0 * unit, bow_cy - 1.2 * unit, 3.6 * unit, 1.2 * unit, 0.44, bow_sheen);

    // Center ribbon knot
    canvas.fill_disc(cx, bow_cy + 1.0 * unit, 3.3 * unit, Rgba::from_u8(252, 214, 128, 255));
    canvas.fill_disc(
        cx - 0.8 * unit,
        bow_cy + 0.2 * unit,
        1.2 * unit,
        Rgba::from_u8(255, 246, 206, 230),
    );

    // 6) Three gently orbiting 4-point pink-gold sparkles around the gift box.
    const ORBIT_COLORS: [(u8, u8, u8); 3] = [
        (255, 226, 146), // warm gold
        (255, 202, 222), // pastel pink
        (255, 246, 202), // soft ivory gold
    ];
    for (i, &(sr, sg, sb)) in ORBIT_COLORS.iter().enumerate() {
        let fi = i as f32;
        let ang = age * 1.15 + fi * (TAU / 3.0);
        let sx = cx + ang.cos() * 31.0 * unit;
        let sy = (box_cy - 4.0 * unit) + ang.sin() * 21.0 * unit;
        let twinkle = 0.62 + 0.38 * (age * 3.4 + fi * 2.1).sin();
        let r_out = (5.4 + 1.4 * twinkle) * unit;
        let r_in = r_out * 0.32;

        canvas.fill_radial_glow(
            sx,
            sy,
            r_out * 1.65,
            Rgba::from_u8(sr, sg, sb, 92).with_alpha_mul(twinkle),
        );
        canvas.fill_four_point_star(
            sx,
            sy,
            r_out,
            r_in,
            age * 0.8 + fi * 0.7,
            Rgba::from_u8(sr, sg, sb, 245).with_alpha_mul(twinkle),
        );
    }
}

/// Click-through desktop surprise gift box & collected sparkle burst overlay.
pub struct DeskGiftOverlay {
    win: CompanionLayeredWindow,
    last_key: Option<(i32, i32, u32, i32, i32, bool, i32)>,
}

impl DeskGiftOverlay {
    /// Creates a new hidden desk gift overlay window.
    pub fn new() -> windows::core::Result<Self> {
        Ok(Self {
            win: CompanionLayeredWindow::create(DESK_GIFT_CANVAS_W, DESK_GIFT_CANVAS_H)?,
            last_key: None,
        })
    }

    /// Updates and presents the desk gift overlay centered on `(params.center_x, params.center_y)`.
    pub fn update(&mut self, params: &DeskGiftRenderParams) -> windows::core::Result<()> {
        if params.collected && (!params.sparkle_secs.is_finite() || params.sparkle_secs <= 0.01) {
            self.hide();
            return Ok(());
        }

        let s = if params.scale.is_finite() {
            params.scale.clamp(0.35, 2.2)
        } else {
            1.0
        };
        let dim = ((DESK_GIFT_CANVAS_W as f32 * s.clamp(0.75, 2.0)).round() as u32).clamp(96, 256);
        let win_x = params.center_x - (dim as i32) / 2;
        let win_y = params.center_y - (dim as i32) / 2;

        let scale_q = (s * 100.0).round() as i32;
        let age_q = if params.age_secs.is_finite() {
            (params.age_secs * 30.0).round() as i32
        } else {
            0
        };
        let sparkle_q = if params.sparkle_secs.is_finite() {
            (params.sparkle_secs * 40.0).round() as i32
        } else {
            0
        };
        let key = (win_x, win_y, dim, scale_q, age_q, params.collected, sparkle_q);
        if self.win.is_visible() && self.last_key == Some(key) {
            return Ok(());
        }

        self.win.ensure_size(dim, dim)?;
        if let Some(pixels) = self.win.pixels_mut() {
            render_desk_gift_overlay(
                pixels,
                dim as usize,
                dim as usize,
                s,
                params.age_secs,
                params.collected,
                params.sparkle_secs,
            );
        }
        self.win.present_at(win_x, win_y, 255)?;
        self.last_key = Some(key);
        Ok(())
    }

    /// Hides the desk gift overlay immediately (`SW_HIDE`, 0 CPU).
    pub fn hide(&mut self) {
        self.win.hide();
        self.last_key = None;
    }

    #[inline]
    pub fn is_visible(&self) -> bool {
        self.win.is_visible()
    }

    #[inline]
    pub fn hwnd(&self) -> HWND {
        self.win.hwnd()
    }

    pub fn ensure_topmost(&self) {
        self.win.ensure_topmost();
    }
}

// ============================================================================
// 4. Unified Companion Overlay Facade (`CompanionOverlaySuite`)
// ============================================================================

/// Lazy-allocated unified facade managing all 3 click-through DeskMew 2.0 companion overlays
/// (`sunbeam`, `toast`, `gift`). Zero native Win32 windows are allocated until first shown.
#[derive(Default)]
pub struct CompanionOverlaySuite {
    pub sunbeam: Option<SunbeamOverlay>,
    pub toast: Option<ToastBubbleOverlay>,
    pub gift: Option<DeskGiftOverlay>,
}

impl CompanionOverlaySuite {
    /// Creates an empty companion overlay suite with zero native window allocations.
    pub const fn new() -> Self {
        Self {
            sunbeam: None,
            toast: None,
            gift: None,
        }
    }

    /// Lazily allocates and updates the afternoon sunlight overlay.
    pub fn update_sunbeam(&mut self, params: &SunbeamRenderParams) -> windows::core::Result<()> {
        if !params.fade_01.is_finite()
            || params.fade_01 <= 0.01
            || params.width < 16
            || params.height < 16
        {
            self.hide_sunbeam();
            return Ok(());
        }
        if self.sunbeam.is_none() {
            self.sunbeam = Some(SunbeamOverlay::new()?);
        }
        if let Some(ov) = self.sunbeam.as_mut() {
            ov.update(params)?;
        }
        Ok(())
    }

    pub fn hide_sunbeam(&mut self) {
        if let Some(ov) = self.sunbeam.as_mut() {
            ov.hide();
        }
    }

    /// Lazily allocates the toast bubble overlay and shows a gentle fading message.
    pub fn show_toast(
        &mut self,
        text: &str,
        anchor_x: i32,
        anchor_y: i32,
        work_area: (i32, i32, i32, i32),
        duration_secs: f32,
    ) -> windows::core::Result<()> {
        if text.trim().is_empty() {
            self.hide_toast();
            return Ok(());
        }
        if self.toast.is_none() {
            self.toast = Some(ToastBubbleOverlay::new()?);
        }
        if let Some(ov) = self.toast.as_mut() {
            ov.show_message(text, anchor_x, anchor_y, work_area, duration_secs);
        }
        Ok(())
    }

    /// Advances the toast bubble fade timeline (no-op if toast is hidden or unallocated).
    pub fn tick_toast(&mut self, dt: f32) -> windows::core::Result<()> {
        if let Some(ov) = self.toast.as_mut() {
            ov.tick(dt)?;
        }
        Ok(())
    }

    pub fn hide_toast(&mut self) {
        if let Some(ov) = self.toast.as_mut() {
            ov.hide();
        }
    }

    /// Lazily allocates and updates the desktop surprise gift box / sparkle burst overlay.
    pub fn update_gift(&mut self, params: &DeskGiftRenderParams) -> windows::core::Result<()> {
        if params.collected && (!params.sparkle_secs.is_finite() || params.sparkle_secs <= 0.01) {
            self.hide_gift();
            return Ok(());
        }
        if self.gift.is_none() {
            self.gift = Some(DeskGiftOverlay::new()?);
        }
        if let Some(ov) = self.gift.as_mut() {
            ov.update(params)?;
        }
        Ok(())
    }

    pub fn hide_gift(&mut self) {
        if let Some(ov) = self.gift.as_mut() {
            ov.hide();
        }
    }

    /// Immediately hides all created companion overlays (`SW_HIDE`, 0 CPU).
    pub fn hide_all(&mut self) {
        self.hide_sunbeam();
        self.hide_toast();
        self.hide_gift();
    }

    /// Reasserts `HWND_TOPMOST` (without activating) on every currently visible overlay.
    pub fn ensure_topmost(&self) {
        if let Some(ov) = self.sunbeam.as_ref() {
            ov.ensure_topmost();
        }
        if let Some(ov) = self.gift.as_ref() {
            ov.ensure_topmost();
        }
        if let Some(ov) = self.toast.as_ref() {
            ov.ensure_topmost();
        }
    }

    /// Returns handles of all currently visible companion overlays for Z-order coordination.
    pub fn active_hwnds(&self) -> Vec<HWND> {
        let mut out = Vec::new();
        if let Some(ov) = self.sunbeam.as_ref() {
            if ov.is_visible() {
                out.push(ov.hwnd());
            }
        }
        if let Some(ov) = self.gift.as_ref() {
            if ov.is_visible() {
                out.push(ov.hwnd());
            }
        }
        if let Some(ov) = self.toast.as_ref() {
            if ov.is_visible() {
                out.push(ov.hwnd());
            }
        }
        out
    }
}

// ============================================================================
// Unit tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_premul_invariant(tag: &str, buf: &[u8]) -> (usize, u8) {
        assert_eq!(buf.len() % 4, 0, "{tag}: buffer length must be a multiple of 4");
        let mut non_zero = 0usize;
        let mut max_a = 0u8;
        for (idx, px) in buf.chunks_exact(4).enumerate() {
            let (b, g, r, a) = (px[0], px[1], px[2], px[3]);
            assert!(
                b <= a && g <= a && r <= a,
                "{tag}: premultiplied BGRA violated at pixel {idx}: bgra=({b},{g},{r},{a})"
            );
            if a > 0 {
                non_zero += 1;
                if a > max_a {
                    max_a = a;
                }
            }
        }
        (non_zero, max_a)
    }

    #[test]
    fn sunbeam_overlay_premul_and_gentle_alpha_cap() {
        let (w, h) = (320usize, 260usize);
        let mut buf = vec![0u8; w * h * 4];

        render_sunbeam_overlay(&mut buf, w, h, 1.0, 0.75);
        let (non_zero, max_a) = assert_premul_invariant("sunbeam_full", &buf);
        assert!(
            non_zero > 5_000,
            "sunbeam should illuminate a gentle area of the canvas, got {non_zero} px"
        );
        assert!(
            (32..=68).contains(&max_a),
            "sunbeam max alpha must remain warm yet restrained (<=68), got {max_a}"
        );

        // Verify warm golden chromaticity (R >= G >= B) on lit pixels.
        let mut warm_checked = 0usize;
        for px in buf.chunks_exact(4) {
            if px[3] >= 24 {
                assert!(
                    px[2] >= px[1] && px[1] >= px[0],
                    "sunbeam pixel should stay warm golden: bgra={px:?}"
                );
                warm_checked += 1;
            }
        }
        assert!(warm_checked > 500, "expected warm sunlit pixels, got {warm_checked}");

        // Fade 0.0 must clear completely.
        render_sunbeam_overlay(&mut buf, w, h, 0.0, 0.75);
        assert!(buf.iter().all(|&b| b == 0), "sunbeam at fade=0.0 must be all zero");
    }

    #[test]
    fn toast_capsule_bg_premul_across_fade_values() {
        let (w, h) = (240usize, 56usize);
        let mut buf0 = vec![0xAAu8; w * h * 4];
        render_toast_capsule_bg(&mut buf0, w, h, 0.0);
        assert!(
            buf0.iter().all(|&b| b == 0),
            "toast capsule at fade=0.0 must clear buffer to zero"
        );

        let mut buf_half = vec![0u8; w * h * 4];
        render_toast_capsule_bg(&mut buf_half, w, h, 0.5);
        let (nz_half, max_half) = assert_premul_invariant("toast_half", &buf_half);
        assert!(nz_half > 2_000, "toast at fade=0.5 too sparse: {nz_half}");
        assert!(max_half <= 140, "toast at fade=0.5 max alpha too high: {max_half}");

        let mut buf_full = vec![0u8; w * h * 4];
        render_toast_capsule_bg(&mut buf_full, w, h, 1.0);
        let (nz_full, max_full) = assert_premul_invariant("toast_full", &buf_full);
        assert!(nz_full > 2_000, "toast at fade=1.0 too sparse: {nz_full}");
        assert!(max_full >= 230, "toast at fade=1.0 should be crisp cream white, got {max_full}");

        // Verify center pixel alpha scales smoothly between 0.5 and 1.0.
        let center_idx = ((h / 2) * w + (w / 2)) * 4;
        let a_half = buf_half[center_idx + 3] as i32;
        let a_full = buf_full[center_idx + 3] as i32;
        assert!(
            (a_half * 2 - a_full).abs() <= 6,
            "toast center alpha mismatch: half={a_half}, full={a_full}"
        );

        // Verify dual-pass GDI text extraction + compositing + fade scaling preserve premul invariant.
        // Simulate 2 pixels: untouched background & 50%-AA deep cocoa glyph (rgb 68,49,40 -> bgr 40,49,68).
        let black = [0u8, 0, 0, 0, 20, 25, 34, 0];
        let white = [255u8, 255, 255, 0, 148, 153, 162, 0];
        let mut extracted = [0u8; 8];
        extract_dual_pass_text_premul(&black, &white, &mut extracted);
        assert_eq!(&extracted[0..4], &[0, 0, 0, 0]);
        assert!(extracted[7] >= 120 && extracted[7] <= 135);
        assert_premul_invariant("dual_pass_extract", &extracted);

        let mut scaled = vec![0u8; w * h * 4];
        scale_premul_bgra(&buf_full, &mut scaled, 0.35);
        assert_premul_invariant("toast_scaled_0_35", &scaled);
    }

    #[test]
    fn desk_gift_overlay_idle_and_sparkle_premul_invariant() {
        let (w, h) = (DESK_GIFT_CANVAS_W as usize, DESK_GIFT_CANVAS_H as usize);
        let mut buf = vec![0u8; w * h * 4];

        // Idle uncollected floating gift box
        render_desk_gift_overlay(&mut buf, w, h, 1.0, 1.25, false, 0.0);
        let (nz_idle, max_idle) = assert_premul_invariant("gift_idle", &buf);
        assert!(nz_idle > 1_200, "idle gift box too sparse: {nz_idle}");
        assert!(max_idle >= 230, "idle gift box should have crisp opaque core, got {max_idle}");

        // Collected pink-gold sparkle burst mid-flight
        render_desk_gift_overlay(&mut buf, w, h, 1.0, 2.0, true, 0.72);
        let (nz_sparkle, max_sparkle) = assert_premul_invariant("gift_sparkle", &buf);
        assert!(nz_sparkle > 300, "collected sparkle burst too sparse: {nz_sparkle}");
        assert!(max_sparkle > 20, "collected sparkle burst too faint: {max_sparkle}");

        // Collected sparkle expired -> cleanly cleared
        render_desk_gift_overlay(&mut buf, w, h, 1.0, 3.0, true, 0.0);
        assert!(
            buf.iter().all(|&b| b == 0),
            "expired sparkle burst must leave buffer completely zero"
        );
    }
}
