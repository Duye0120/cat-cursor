//! Procedural 32x32 ARGB cute cat-head icon generator for the Windows system tray.
//! Zero external image assets required.

use core::ffi::c_void;
use core::mem::size_of;
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HBITMAP,
};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, DestroyIcon, HICON, ICONINFO};

use cat_core::CatSkin;

/// Compute tight square crop `(center_x, center_y, side)` covering pixels with `alpha >= alpha_thresh`
/// at `fill_ratio` (e.g. `0.92` leaves a subtle 4% margin on each edge).
pub fn tight_alpha_square_crop(
    rgba: &[u8],
    src_w: u32,
    src_h: u32,
    alpha_thresh: u8,
    fill_ratio: f32,
) -> Option<(f32, f32, f32)> {
    let w = src_w as usize;
    let h = src_h as usize;
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return None;
    }
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0usize;
    let mut max_y = 0usize;
    let mut found = false;
    for y in 0..h {
        let row = y * w * 4;
        for x in 0..w {
            if rgba[row + x * 4 + 3] >= alpha_thresh {
                found = true;
                if x < min_x {
                    min_x = x;
                }
                if y < min_y {
                    min_y = y;
                }
                if x > max_x {
                    max_x = x;
                }
                if y > max_y {
                    max_y = y;
                }
            }
        }
    }
    if !found {
        return None;
    }
    let bw = (max_x - min_x + 1) as f32;
    let bh = (max_y - min_y + 1) as f32;
    let cx = (min_x + max_x) as f32 * 0.5 + 0.5;
    let cy = (min_y + max_y) as f32 * 0.5 + 0.5;
    let side = bw.max(bh) / fill_ratio.clamp(0.4, 1.0);
    Some((cx, cy, side.max(1.0)))
}

/// Destroy an `HICON` handle created by [`create_hicon_from_rgba`] (no-op for `0`).
pub fn destroy_hicon(hicon: isize) {
    if hicon != 0 {
        unsafe {
            let _ = DestroyIcon(HICON(hicon as *mut c_void));
        }
    }
}

/// Build a crisp true-color `target_px × target_px` Win32 `HICON` from a premultiplied RGBA buffer.
/// Automatically finds the tight `alpha >= 16` bounding box, crops square centered with ~92% fill,
/// resamples via premultiplied area-average filtering, and immediately frees temporary `HBITMAP`s.
pub fn create_hicon_from_rgba(
    premul_rgba: &[u8],
    src_w: u32,
    src_h: u32,
    target_px: u32,
) -> isize {
    let dst = target_px.clamp(16, 256) as usize;
    let Some((cx, cy, side)) = tight_alpha_square_crop(premul_rgba, src_w, src_h, 16, 0.92) else {
        return 0;
    };
    let sw = src_w as i32;
    let sh = src_h as i32;
    let half = side * 0.5;
    let x0 = cx - half;
    let y0 = cy - half;
    let step = side / dst as f32;

    // Resample in premultiplied float space (supersampled 2×2 box per destination pixel for sharp edges)
    let mut bgra = vec![0u8; dst * dst * 4];
    for dy in 0..dst {
        for dx in 0..dst {
            let mut sum_r = 0.0f32;
            let mut sum_g = 0.0f32;
            let mut sum_b = 0.0f32;
            let mut sum_a = 0.0f32;
            let samples = 4.0f32;
            for sy_i in 0..2 {
                for sx_i in 0..2 {
                    let fx = x0 + (dx as f32 + (sx_i as f32 + 0.5) * 0.5) * step - 0.5;
                    let fy = y0 + (dy as f32 + (sy_i as f32 + 0.5) * 0.5) * step - 0.5;
                    let ix = fx.floor() as i32;
                    let iy = fy.floor() as i32;
                    let tx = fx - ix as f32;
                    let ty = fy - iy as f32;

                    let sample_px = |px: i32, py: i32| -> [f32; 4] {
                        if px < 0 || py < 0 || px >= sw || py >= sh {
                            return [0.0; 4];
                        }
                        let i = ((py * sw + px) * 4) as usize;
                        [
                            premul_rgba[i] as f32,
                            premul_rgba[i + 1] as f32,
                            premul_rgba[i + 2] as f32,
                            premul_rgba[i + 3] as f32,
                        ]
                    };

                    let p00 = sample_px(ix, iy);
                    let p10 = sample_px(ix + 1, iy);
                    let p01 = sample_px(ix, iy + 1);
                    let p11 = sample_px(ix + 1, iy + 1);
                    let w00 = (1.0 - tx) * (1.0 - ty);
                    let w10 = tx * (1.0 - ty);
                    let w01 = (1.0 - tx) * ty;
                    let w11 = tx * ty;
                    sum_r += p00[0] * w00 + p10[0] * w10 + p01[0] * w01 + p11[0] * w11;
                    sum_g += p00[1] * w00 + p10[1] * w10 + p01[1] * w01 + p11[1] * w11;
                    sum_b += p00[2] * w00 + p10[2] * w10 + p01[2] * w01 + p11[2] * w11;
                    sum_a += p00[3] * w00 + p10[3] * w10 + p01[3] * w01 + p11[3] * w11;
                }
            }
            let pr = (sum_r / samples).clamp(0.0, 255.0);
            let pg = (sum_g / samples).clamp(0.0, 255.0);
            let pb = (sum_b / samples).clamp(0.0, 255.0);
            let pa = (sum_a / samples).clamp(0.0, 255.0);
            let out_i = (dy * dst + dx) * 4;
            // Win32 32bpp alpha icons use un-premultiplied BGRA for crisp anti-aliased rims
            if pa > 1.0 {
                let inv = 255.0 / pa;
                bgra[out_i] = (pb * inv).clamp(0.0, 255.0) as u8;
                bgra[out_i + 1] = (pg * inv).clamp(0.0, 255.0) as u8;
                bgra[out_i + 2] = (pr * inv).clamp(0.0, 255.0) as u8;
                bgra[out_i + 3] = pa.round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    unsafe {
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: dst as i32,
                biHeight: -(dst as i32), // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = core::ptr::null_mut();
        let Ok(color_bmp) = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else {
            return 0;
        };
        if color_bmp.is_invalid() || bits.is_null() {
            if !color_bmp.is_invalid() {
                let _ = DeleteObject(color_bmp);
            }
            return 0;
        }
        core::ptr::copy_nonoverlapping(bgra.as_ptr(), bits as *mut u8, bgra.len());

        // 1bpp AND mask (DWORD-aligned row stride)
        let row_bytes = ((dst + 31) / 32) * 4;
        let mask_bits = vec![0u8; row_bytes * dst];
        let mask_bmp: HBITMAP =
            CreateBitmap(dst as i32, dst as i32, 1, 1, Some(mask_bits.as_ptr() as *const _));
        if mask_bmp.is_invalid() {
            let _ = DeleteObject(color_bmp);
            return 0;
        }
        let icon_info = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask_bmp,
            hbmColor: color_bmp,
        };
        let hicon = CreateIconIndirect(&icon_info)
            .map(|h| h.0 as isize)
            .unwrap_or(0);
        let _ = DeleteObject(color_bmp);
        let _ = DeleteObject(mask_bmp);
        hicon
    }
}

/// Build a crisp procedural 32×32 ARGB `HICON` representing the active cat skin.
pub fn create_cat_tray_icon(skin: CatSkin) -> Option<HICON> {
    const W: i32 = 32;
    const H: i32 = 32;
    let mut bgra = vec![0u8; (W * H * 4) as usize];

    let (coat, point, inner_ear, eye_col) = match skin {
        CatSkin::Siamese => (
            (242u8, 229u8, 206u8), // warm cream
            (62u8, 42u8, 34u8),    // seal espresso point
            (182u8, 128u8, 118u8), // soft mocha pink
            (92u8, 188u8, 248u8),  // ice blue
        ),
        CatSkin::SmokyTabby => (
            (64u8, 67u8, 74u8),    // smoke charcoal
            (28u8, 30u8, 36u8),    // dark tabby stripe
            (132u8, 112u8, 122u8), // dusty mauve
            (196u8, 218u8, 86u8),  // lemon green
        ),
    };

    let sd_ellipse = |x: f32, y: f32, cx: f32, cy: f32, rx: f32, ry: f32| -> f32 {
        let dx = (x - cx) / rx;
        let dy = (y - cy) / ry;
        ((dx * dx + dy * dy).sqrt() - 1.0) * rx.min(ry)
    };

    let sd_tri_ear = |px: f32, py: f32, side: f32| -> f32 {
        let x = 16.0 + (px - 16.0) * side;
        // Centered roughly around (8.2, 7.2) in 0..32 coords
        let bx = 16.0 + 7.5;
        let tip_x = 16.0 + 11.4;
        let base_y = 14.0;
        let tip_y = 3.2;
        let tx = (py - tip_y) / (base_y - tip_y);
        if tx < 0.0 || tx > 1.05 {
            return 10.0;
        }
        let cx = tip_x + (bx - 1.6 - tip_x) * tx;
        let half_w = 0.8 + 4.4 * tx;
        (x - cx).abs() - half_w
    };

    for y in 0..H {
        for x in 0..W {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;

            let d_head = sd_ellipse(fx, fy, 16.0, 18.8, 11.4, 9.6);
            let d_el = sd_tri_ear(fx, fy, 1.0);
            let d_er = sd_tri_ear(fx, fy, -1.0);
            let d_cat = d_head.min(d_el).min(d_er);

            // Crisp white sticker rim (1.6px) for visibility on both dark & light taskbars
            let outline_a = (1.0 - ((d_cat - 1.45) / 0.85).clamp(0.0, 1.0)).clamp(0.0, 1.0);
            if outline_a <= 0.01 {
                continue;
            }

            let mut r = 255.0f32;
            let mut g = 255.0f32;
            let mut b = 255.0f32;

            let body_a = (1.0 - ((d_cat + 0.15) / 0.85).clamp(0.0, 1.0)).clamp(0.0, 1.0);
            if body_a > 0.01 {
                let mut cr = coat.0 as f32;
                let mut cg = coat.1 as f32;
                let mut cb = coat.2 as f32;

                // Point mask (Siamese) or forehead stripes (Tabby)
                if d_el < 0.8 || d_er < 0.8 {
                    cr = point.0 as f32;
                    cg = point.1 as f32;
                    cb = point.2 as f32;
                    // Inner ear concavity
                    let side = if fx >= 16.0 { 1.0 } else { -1.0 };
                    let de = sd_tri_ear(fx, fy + 1.0, side) + 2.0;
                    if de < 0.0 && fy > 6.5 && fy < 13.0 {
                        cr = inner_ear.0 as f32;
                        cg = inner_ear.1 as f32;
                        cb = inner_ear.2 as f32;
                    }
                } else {
                    let face_d = sd_ellipse(fx, fy, 16.0, 20.5, 8.2, 6.2);
                    if skin == CatSkin::Siamese && face_d < 0.8 {
                        let t = (1.0 - (face_d + 2.5) / 3.3).clamp(0.0, 1.0);
                        cr = cr * (1.0 - t) + point.0 as f32 * t;
                        cg = cg * (1.0 - t) + point.1 as f32 * t;
                        cb = cb * (1.0 - t) + point.2 as f32 * t;
                    } else if skin == CatSkin::SmokyTabby && fy < 15.0 {
                        let m = ((fx - 16.0) * 1.15).cos();
                        if m > 0.45 {
                            cr = point.0 as f32;
                            cg = point.1 as f32;
                            cb = point.2 as f32;
                        }
                    }
                }

                // Bright glassy eyes
                for side in [-1.0f32, 1.0f32] {
                    let ex = 16.0 + side * 4.4;
                    let ey = 18.6;
                    let de = ((fx - ex).powi(2) + (fy - ey).powi(2)).sqrt();
                    if de < 2.6 {
                        cr = eye_col.0 as f32;
                        cg = eye_col.1 as f32;
                        cb = eye_col.2 as f32;
                        if de < 1.3 {
                            cr = 18.0;
                            cg = 22.0;
                            cb = 32.0;
                        }
                    }
                    // Tiny white starlight catchlight
                    let dh = ((fx - (ex - 0.8)).powi(2) + (fy - (ey - 0.8)).powi(2)).sqrt();
                    if dh < 0.72 {
                        cr = 255.0;
                        cg = 255.0;
                        cb = 255.0;
                    }
                }

                // Cute tiny nose
                let dn = ((fx - 16.0).powi(2) * 0.8 + (fy - 22.0).powi(2) * 1.4).sqrt();
                if dn < 1.35 {
                    cr = point.0 as f32 * 0.7;
                    cg = point.1 as f32 * 0.7;
                    cb = point.2 as f32 * 0.7;
                }

                r = r * (1.0 - body_a) + cr * body_a;
                g = g * (1.0 - body_a) + cg * body_a;
                b = b * (1.0 - body_a) + cb * body_a;
            }

            let idx = ((y * W + x) * 4) as usize;
            bgra[idx] = b.clamp(0.0, 255.0) as u8;
            bgra[idx + 1] = g.clamp(0.0, 255.0) as u8;
            bgra[idx + 2] = r.clamp(0.0, 255.0) as u8;
            bgra[idx + 3] = (outline_a * 255.0).clamp(0.0, 255.0) as u8;
        }
    }

    unsafe {
        let color_bmp: HBITMAP = CreateBitmap(W, H, 1, 32, Some(bgra.as_ptr() as *const _));
        if color_bmp.is_invalid() {
            return None;
        }
        let mask_bits = vec![0u8; ((W * H) / 8) as usize];
        let mask_bmp: HBITMAP = CreateBitmap(W, H, 1, 1, Some(mask_bits.as_ptr() as *const _));
        if mask_bmp.is_invalid() {
            let _ = DeleteObject(color_bmp);
            return None;
        }
        let icon_info = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask_bmp,
            hbmColor: color_bmp,
        };
        let icon = CreateIconIndirect(&icon_info).ok();
        let _ = DeleteObject(color_bmp);
        let _ = DeleteObject(mask_bmp);
        icon
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tight_crop_centers_on_non_transparent_bbox_and_handles_empty() {
        let mut empty = vec![0u8; 32 * 32 * 4];
        assert!(tight_alpha_square_crop(&empty, 32, 32, 16, 0.92).is_none());

        // Fill a 20x10 opaque block from x=[10..30), y=[20..30) in a 64x64 image
        let w = 64u32;
        let h = 64u32;
        empty = vec![0u8; (w * h * 4) as usize];
        for y in 20..30 {
            for x in 10..30 {
                let i = ((y * w + x) * 4) as usize;
                empty[i] = 240;
                empty[i + 1] = 210;
                empty[i + 2] = 170;
                empty[i + 3] = 255;
            }
        }
        let (cx, cy, side) = tight_alpha_square_crop(&empty, w, h, 16, 0.92).expect("crop");
        assert!((cx - 20.0).abs() < 0.01, "cx={cx}");
        assert!((cy - 25.0).abs() < 0.01, "cy={cy}");
        assert!((side - (20.0 / 0.92)).abs() < 0.05, "side={side}");
    }

    #[test]
    fn create_hicon_from_rgba_succeeds_and_destroys_cleanly() {
        let w = 64u32;
        let h = 64u32;
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for y in 12..52 {
            for x in 16..48 {
                let i = ((y * w + x) * 4) as usize;
                rgba[i] = 240;
                rgba[i + 1] = 220;
                rgba[i + 2] = 190;
                rgba[i + 3] = 255;
            }
        }
        let hicon = create_hicon_from_rgba(&rgba, w, h, 32);
        assert_ne!(hicon, 0, "expected valid non-zero HICON");
        destroy_hicon(hicon);
        assert_eq!(create_hicon_from_rgba(&[], 0, 0, 32), 0);
    }
}
