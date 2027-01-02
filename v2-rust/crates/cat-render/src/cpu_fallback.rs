//! Lightweight pure-Rust CPU fallback software rasterizer (`CpuFallbackRenderer`).
//!
//! Activated when no DX12 GPU adapter is available or GPU device recovery repeatedly fails.
//! Projects `CatRig3D` onto a premultiplied RGBA8/BGRA8 canvas with:
//! - Ground contact shadow
//! - Depth-sorted chibi plush silhouette (7-segment spine, 14-segment tail, 4 IK limbs, head & ears)
//! - Breed-accurate markings (Seal-Point Siamese & Smoky Tabby), expressive eyes/nose/mouth,
//!   mini dried fish, rain umbrella, and simplified accessory cues
//! - 3.65px die-cut white sticker outline
//! - Optional `RenderExtraFx` overlays (`show_bones`, `angel_halo`, `paper_boom`, `paper_flutter`)
//! - Strict premultiplied alpha invariant (`r <= a`, `g <= a`, `b <= a`) on every pixel.

use glam::{Vec2, Vec3};

use cat_core::{
    BreedMetrics, CatAccessory, CatRig3D, CatSkin, CAMERA_ELEV_RAD, SPINE_COUNT, TAIL_COUNT,
};

use crate::uniforms::RenderExtraFx;

/// Output channel order for [`CpuFallbackRenderer`]. Both variants are strictly premultiplied (`rgb <= a`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PixelFormat {
    /// Premultiplied `[R, G, B, A]` (suitable for offscreen PNG / icon / wgpu texture upload).
    Rgba8Premul,
    /// Premultiplied `[B, G, R, A]` (suitable for Win32 `UpdateLayeredWindow` / GDI DIB section).
    Bgra8Premul,
}

#[derive(Debug, Clone, Copy)]
enum PrimitiveKind {
    Capsule {
        a: Vec2,
        b: Vec2,
        ra: f32,
        rb: f32,
    },
    Ellipse {
        center: Vec2,
        rx: f32,
        ry: f32,
    },
}

#[derive(Debug, Clone, Copy)]
struct DrawPrimitive {
    depth: f32,
    kind: PrimitiveKind,
    base_rgb: [f32; 3],
    rim_rgb: [f32; 3],
    is_head: bool,
}

/// Reusable pure-Rust CPU software fallback renderer with zero per-frame scratch reallocations.
#[derive(Debug, Default)]
pub struct CpuFallbackRenderer {
    body_buf: Vec<[f32; 4]>,
    shadow_a: Vec<f32>,
    primitives: Vec<DrawPrimitive>,
}

impl CpuFallbackRenderer {
    pub fn new() -> Self {
        Self {
            body_buf: Vec::new(),
            shadow_a: Vec::new(),
            primitives: Vec::with_capacity(48),
        }
    }

    /// Renders a premultiplied RGBA8 frame (`width * height * 4` bytes, strictly `r, g, b <= a`).
    pub fn render_rgba(
        &mut self,
        rig: &CatRig3D,
        width: u32,
        height: u32,
        center: Vec2,
        scale: f32,
        time_secs: f32,
        extra_fx: RenderExtraFx,
    ) -> Vec<u8> {
        let mut out = Vec::new();
        self.render_into(
            rig,
            width,
            height,
            center,
            scale,
            time_secs,
            extra_fx,
            PixelFormat::Rgba8Premul,
            &mut out,
        );
        out
    }

    /// Renders a premultiplied BGRA8 frame (`width * height * 4` bytes, strictly `b, g, r <= a`),
    /// ready for Win32 `UpdateLayeredWindow` / 32-bpp DIB fallback presentation.
    pub fn render_bgra(
        &mut self,
        rig: &CatRig3D,
        width: u32,
        height: u32,
        center: Vec2,
        scale: f32,
        time_secs: f32,
        extra_fx: RenderExtraFx,
    ) -> Vec<u8> {
        let mut out = Vec::new();
        self.render_into(
            rig,
            width,
            height,
            center,
            scale,
            time_secs,
            extra_fx,
            PixelFormat::Bgra8Premul,
            &mut out,
        );
        out
    }

    /// Renders directly into a caller-provided byte buffer (`out` is resized to `width * height * 4`).
    #[allow(clippy::too_many_arguments)]
    pub fn render_into(
        &mut self,
        rig: &CatRig3D,
        width: u32,
        height: u32,
        center: Vec2,
        scale: f32,
        time_secs: f32,
        extra_fx: RenderExtraFx,
        format: PixelFormat,
        out: &mut Vec<u8>,
    ) {
        let w = width.max(1) as usize;
        let h = height.max(1) as usize;
        let total = w * h;
        let s = scale.max(0.25);

        self.body_buf.resize(total, [0.0; 4]);
        self.body_buf.fill([0.0; 4]);
        self.shadow_a.resize(total, 0.0);
        self.shadow_a.fill(0.0);
        self.primitives.clear();

        let sin_e = CAMERA_ELEV_RAD.sin();
        let cos_e = CAMERA_ELEV_RAD.cos();
        let cat_sink = rig.cat_sink.max(0.0);
        let flutter = extra_fx.paper_flutter.clamp(0.0, 1.0);
        let flutter_sway = if flutter > 0.02 {
            Vec2::new((time_secs * 3.8).sin() * 3.5 * s * flutter, 0.0)
        } else {
            Vec2::ZERO
        };
        let eff_center = center + flutter_sway;

        let project = |p: Vec3| -> (Vec2, f32) {
            let mut pt = CatRig3D::project_point(p, eff_center, s);
            pt.y += cat_sink;
            // Higher depth = closer to camera along view_dir = (0, sin_e, cos_e)
            let depth = p.y * sin_e + p.z * cos_e;
            (pt, depth)
        };

        let metrics = BreedMetrics::for_skin(rig.skin);
        let is_siamese = rig.skin == CatSkin::Siamese;
        let ls = metrics.limb_scale;

        // Coat palette matching cat_sdf.wgsl matte flock look
        let (body_col, body_rim, dark_col, ear_col, tail_tip_col) = if is_siamese {
            (
                [0.945, 0.895, 0.805],
                [1.00, 0.97, 0.90],
                [0.215, 0.155, 0.125],
                [0.23, 0.16, 0.13],
                [0.20, 0.14, 0.115],
            )
        } else {
            (
                [0.225, 0.232, 0.248],
                [0.68, 0.71, 0.76],
                [0.075, 0.080, 0.090],
                [0.105, 0.110, 0.122],
                [0.065, 0.068, 0.078],
            )
        };

        // 1. Ground contact shadow
        let shadow_alpha = rig.shadow_alpha.clamp(0.0, 1.0);
        if shadow_alpha > 0.01 {
            let sh_world = Vec3::new(
                (rig.spine[0].x + rig.spine[4].x) * 0.5 + 3.5,
                0.0,
                (rig.spine[0].z + rig.spine[4].z) * 0.5 - 2.0,
            );
            let (sh_c, _) = project(sh_world);
            let sh_scale = rig.shadow_scale.max(0.35);
            let rx = (27.0 * sh_scale * s).max(2.0);
            let ry = (11.5 * sh_scale * s).max(2.0);
            self.rasterize_shadow_ellipse(w, h, sh_c, rx, ry, shadow_alpha);
        }

        // 2. Collect depth-sorted chibi primitives
        // 2a. 7-segment spine (+ optional Stage B liquid mochi puddle melt base)
        let liq = rig.liquid_melt.clamp(0.0, 1.0);
        if liq > 0.02 {
            let puddle_w = Vec3::new(
                (rig.spine[0].x + rig.spine[4].x) * 0.5,
                4.6 + (1.0 - liq) * 3.4,
                (rig.spine[0].z + rig.spine[4].z) * 0.5,
            );
            let (pp, pd) = project(puddle_w);
            self.primitives.push(DrawPrimitive {
                depth: pd - 2.0,
                kind: PrimitiveKind::Ellipse {
                    center: pp,
                    rx: (15.0 + liq * 19.5) * metrics.torso_scale * s,
                    ry: (9.2 + liq * 3.8) * metrics.torso_scale * s,
                },
                base_rgb: body_col,
                rim_rgb: body_rim,
                is_head: false,
            });
        }
        for i in 0..(SPINE_COUNT - 1) {
            let (pa, da) = project(rig.spine[i]);
            let (pb, db) = project(rig.spine[i + 1]);
            let mut seg_col = body_col;
            if is_siamese && (i == 1 || i == 2) {
                seg_col = lerp_rgb(body_col, [0.58, 0.48, 0.39], 0.35);
            } else if !is_siamese && i == 4 {
                seg_col = lerp_rgb(body_col, [0.52, 0.54, 0.58], 0.30);
            }
            self.primitives.push(DrawPrimitive {
                depth: (da + db) * 0.5,
                kind: PrimitiveKind::Capsule {
                    a: pa,
                    b: pb,
                    ra: rig.spine_r[i] * s,
                    rb: rig.spine_r[i + 1] * s,
                },
                base_rgb: seg_col,
                rim_rgb: body_rim,
                is_head: false,
            });
        }

        // 2b. 14-segment tail
        for i in 0..(TAIL_COUNT - 1) {
            let (pa, da) = project(rig.tail[i]);
            let (pb, db) = project(rig.tail[i + 1]);
            let t = i as f32 / (TAIL_COUNT - 1) as f32;
            let seg_col = if is_siamese {
                lerp_rgb([0.45, 0.36, 0.29], tail_tip_col, t)
            } else if i % 2 == 0 {
                body_col
            } else {
                tail_tip_col
            };
            self.primitives.push(DrawPrimitive {
                depth: (da + db) * 0.5,
                kind: PrimitiveKind::Capsule {
                    a: pa,
                    b: pb,
                    ra: rig.tail_r[i] * s,
                    rb: rig.tail_r[i + 1] * s,
                },
                base_rgb: seg_col,
                rim_rgb: body_rim,
                is_head: false,
            });
        }

        // 2c. 4 two-bone IK limbs
        let limbs = [
            (rig.leg_fl, 5.0 * ls, 4.4 * ls, 4.4 * ls),
            (rig.leg_fr, 5.0 * ls, 4.4 * ls, 4.4 * ls),
            (rig.leg_bl, 5.5 * ls, 4.6 * ls, 4.4 * ls),
            (rig.leg_br, 5.5 * ls, 4.6 * ls, 4.4 * ls),
        ];
        for (limb, r_top, r_mid, r_paw) in limbs {
            let (p_root, d_root) = project(limb.root);
            let (p_mid, d_mid) = project(limb.mid);
            let (p_foot, d_foot) = project(limb.foot);
            let paw_bonus = 1.0 + limb.paw_spread.clamp(0.0, 1.0) * 0.18;
            self.primitives.push(DrawPrimitive {
                depth: (d_root + d_mid) * 0.5,
                kind: PrimitiveKind::Capsule {
                    a: p_root,
                    b: p_mid,
                    ra: r_top * s,
                    rb: r_mid * s,
                },
                base_rgb: body_col,
                rim_rgb: body_rim,
                is_head: false,
            });
            self.primitives.push(DrawPrimitive {
                depth: (d_mid + d_foot) * 0.5,
                kind: PrimitiveKind::Capsule {
                    a: p_mid,
                    b: p_foot,
                    ra: r_mid * s,
                    rb: r_paw * paw_bonus * s,
                },
                base_rgb: dark_col,
                rim_rgb: body_rim,
                is_head: false,
            });
        }

        // 2d. Ears
        let ear_r0 = if is_siamese { 7.6 } else { 8.0 };
        let ear_r1 = if is_siamese { 2.0 } else { 2.2 };
        for ear in [rig.ear_l, rig.ear_r] {
            let (pb, db) = project(ear.base);
            let (pt, dt) = project(ear.tip);
            self.primitives.push(DrawPrimitive {
                depth: (db + dt) * 0.5,
                kind: PrimitiveKind::Capsule {
                    a: pb,
                    b: pt,
                    ra: ear_r0 * s,
                    rb: ear_r1 * s,
                },
                base_rgb: ear_col,
                rim_rgb: body_rim,
                is_head: false,
            });
        }

        // 2e. Chibi head ellipsoid
        let hsq = rig.head_squash.clamp(0.0, 1.0);
        let (head_c, head_depth) = project(rig.head_pos);
        let head_rx = (if is_siamese { 21.0 } else { 23.0 }) * (1.0 + hsq * 0.08) * s;
        let head_ry = (if is_siamese { 17.6 } else { 18.4 }) * (1.0 - hsq * 0.14) * s;
        self.primitives.push(DrawPrimitive {
            depth: head_depth + 2.0,
            kind: PrimitiveKind::Ellipse {
                center: head_c,
                rx: head_rx,
                ry: head_ry,
            },
            base_rgb: body_col,
            rim_rgb: body_rim,
            is_head: true,
        });

        // 2f. Simplified accessory cues so accessory changes stay recognizable in fallback mode
        match rig.accessory {
            CatAccessory::None => {}
            CatAccessory::BellCollar => {
                let collar_w = rig.spine[6] * 0.48 + rig.spine[4] * 0.52;
                let (c_p, c_d) = project(collar_w - rig.body_up * 2.0 + rig.body_fwd * 10.0);
                self.primitives.push(DrawPrimitive {
                    depth: c_d + 6.0,
                    kind: PrimitiveKind::Ellipse {
                        center: c_p,
                        rx: 9.5 * s,
                        ry: 3.4 * s,
                    },
                    base_rgb: [0.86, 0.14, 0.18],
                    rim_rgb: [1.0, 0.52, 0.52],
                    is_head: false,
                });
                let (b_p, b_d) = project(collar_w - rig.body_up * 5.0 + rig.body_fwd * 13.0);
                self.primitives.push(DrawPrimitive {
                    depth: b_d + 8.0,
                    kind: PrimitiveKind::Ellipse {
                        center: b_p,
                        rx: 4.1 * s,
                        ry: 4.1 * s,
                    },
                    base_rgb: [0.98, 0.79, 0.24],
                    rim_rgb: [1.0, 0.96, 0.72],
                    is_head: false,
                });
            }
            CatAccessory::Scarf => {
                let collar_w = rig.spine[6] * 0.48 + rig.spine[4] * 0.52;
                let (c_p, c_d) = project(collar_w + rig.body_fwd * 10.0);
                self.primitives.push(DrawPrimitive {
                    depth: c_d + 6.0,
                    kind: PrimitiveKind::Ellipse {
                        center: c_p,
                        rx: 12.5 * s,
                        ry: 4.8 * s,
                    },
                    base_rgb: [0.28, 0.72, 0.64],
                    rim_rgb: [0.86, 0.98, 0.95],
                    is_head: false,
                });
            }
            CatAccessory::PinkBow => {
                let collar_w = rig.spine[6] * 0.48 + rig.spine[4] * 0.52;
                let (b_p, b_d) = project(collar_w - rig.body_up * 3.0 + rig.body_fwd * 13.0);
                self.primitives.push(DrawPrimitive {
                    depth: b_d + 7.0,
                    kind: PrimitiveKind::Ellipse {
                        center: b_p,
                        rx: 8.5 * s,
                        ry: 4.2 * s,
                    },
                    base_rgb: [0.96, 0.56, 0.70],
                    rim_rgb: [1.0, 0.86, 0.91],
                    is_head: false,
                });
            }
            CatAccessory::Tangerine => {
                let (o_p, o_d) = project(rig.head_pos + rig.head_up * 19.2);
                self.primitives.push(DrawPrimitive {
                    depth: o_d + 8.0,
                    kind: PrimitiveKind::Ellipse {
                        center: o_p,
                        rx: 7.4 * s,
                        ry: 5.8 * s,
                    },
                    base_rgb: [0.99, 0.55, 0.10],
                    rim_rgb: [1.0, 0.84, 0.52],
                    is_head: false,
                });
            }
            CatAccessory::Crown => {
                let (k_p, k_d) = project(rig.head_pos + rig.head_up * 19.5);
                self.primitives.push(DrawPrimitive {
                    depth: k_d + 8.0,
                    kind: PrimitiveKind::Ellipse {
                        center: k_p,
                        rx: 8.5 * s,
                        ry: 5.2 * s,
                    },
                    base_rgb: [0.965, 0.784, 0.298],
                    rim_rgb: [1.0, 0.95, 0.72],
                    is_head: false,
                });
            }
            CatAccessory::Headphones => {
                let (l_p, l_d) = project(rig.head_pos + rig.head_right * 20.5);
                let (r_p, r_d) = project(rig.head_pos - rig.head_right * 20.5);
                for (ep, ed) in [(l_p, l_d), (r_p, r_d)] {
                    self.primitives.push(DrawPrimitive {
                        depth: ed + 6.0,
                        kind: PrimitiveKind::Ellipse {
                            center: ep,
                            rx: 4.8 * s,
                            ry: 7.4 * s,
                        },
                        base_rgb: [0.17, 0.18, 0.21],
                        rim_rgb: [0.99, 0.55, 0.10],
                        is_head: false,
                    });
                }
            }
            CatAccessory::Sunglasses | CatAccessory::Glasses => {}
            CatAccessory::Beret => {
                let (b_p, b_d) = project(rig.head_pos + rig.head_up * 18.8 + rig.head_right * 1.8);
                self.primitives.push(DrawPrimitive {
                    depth: b_d + 8.0,
                    kind: PrimitiveKind::Ellipse {
                        center: b_p,
                        rx: 13.0 * s,
                        ry: 5.2 * s,
                    },
                    base_rgb: [0.85, 0.69, 0.51],
                    rim_rgb: [1.0, 0.94, 0.84],
                    is_head: false,
                });
            }
            CatAccessory::Hairclip => {
                let (c_p, c_d) = project(
                    rig.head_pos
                        + rig.head_right * 11.4
                        + rig.head_up * 11.8
                        + rig.head_fwd * 10.5,
                );
                self.primitives.push(DrawPrimitive {
                    depth: c_d + 8.0,
                    kind: PrimitiveKind::Ellipse {
                        center: c_p,
                        rx: 3.4 * s,
                        ry: 4.0 * s,
                    },
                    base_rgb: [0.93, 0.20, 0.26],
                    rim_rgb: [1.0, 0.72, 0.74],
                    is_head: false,
                });
            }
        }

        // 2g. Optional mini rain umbrella canopy above head
        let umb = rig.rain_umbrella.clamp(0.0, 1.0);
        if umb > 0.08 {
            let (u_p, u_d) =
                project(rig.head_pos + Vec3::new(2.0 * umb, (28.0 + 6.0 * umb) * metrics.head_scale, -1.0));
            self.primitives.push(DrawPrimitive {
                depth: u_d + 10.0,
                kind: PrimitiveKind::Ellipse {
                    center: u_p,
                    rx: 28.0 * umb * s,
                    ry: 12.5 * umb * s,
                },
                base_rgb: [0.99, 0.68, 0.52],
                rim_rgb: [1.0, 0.96, 0.86],
                is_head: false,
            });
        }

        // Back-to-front painter's sort
        self.primitives.sort_by(|a, b| a.depth.total_cmp(&b.depth));

        // Track tight dirty bounding box for fast outer white outline pass
        let mut min_x = w as i32;
        let mut min_y = h as i32;
        let mut max_x = 0_i32;
        let mut max_y = 0_i32;

        let prims_len = self.primitives.len();
        for idx in 0..prims_len {
            let prim = self.primitives[idx];
            self.rasterize_primitive(
                w,
                h,
                prim,
                is_siamese,
                rig.night_warmth.clamp(0.0, 1.0),
                &mut min_x,
                &mut min_y,
                &mut max_x,
                &mut max_y,
            );
        }

        // 3. Facial features (eyes, nose, :3 smile, sunglasses, dried fish) when face is visible
        if rig.head_fwd.z > -0.25 {
            self.rasterize_face(w, h, rig, s, &project);
        }

        // 4. Composite ground shadow + 3.65px die-cut white sticker outline + cat body
        let outline_px = (3.65 * s).clamp(1.2, 8.0);
        let outline_rad = (outline_px + 1.5).ceil() as i32;
        let nw = rig.night_warmth.clamp(0.0, 1.0);
        let out_col = [0.992, 0.990 - nw * 0.02, 0.985 - nw * 0.05];
        let sh_col = [0.08_f32, 0.09_f32, 0.12_f32];

        let bx0 = (min_x - outline_rad).clamp(0, w as i32 - 1);
        let by0 = (min_y - outline_rad).clamp(0, h as i32 - 1);
        let bx1 = (max_x + outline_rad).clamp(0, w as i32 - 1);
        let by1 = (max_y + outline_rad).clamp(0, h as i32 - 1);
        let has_body = min_x <= max_x && min_y <= max_y;

        // Reuse output buffer directly
        out.resize(total * 4, 0);
        out.fill(0);

        let halo_str = extra_fx.angel_halo.clamp(0.0, 1.0);
        let boom_str = extra_fx.paper_boom.clamp(0.0, 1.0);
        let show_bones = extra_fx.show_bones;
        let portal_open = rig.portal_open.clamp(0.0, 1.15);
        let portal_cx = eff_center.x;
        let portal_cy = eff_center.y - 4.0 * s;
        let portal_rx = (34.0 * s * portal_open).max(1.0);
        let portal_ry = (12.0 * s * portal_open).max(1.0);

        let halo_c = if halo_str > 0.02 {
            let (hc, _) = project(
                rig.head_pos
                    + Vec3::new(0.0, (24.0 + (time_secs * 3.6).sin() * 2.2) * metrics.head_scale, 0.0),
            );
            Vec2::new(hc.x, hc.y.max(13.0 * s))
        } else {
            Vec2::ZERO
        };
        let (boom_c, _) = project(rig.spine[2]);

        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let pxf = x as f32 + 0.5;
                let pyf = y as f32 + 0.5;

                // Stage B spatial cat portal background & front lip mask
                let mut portal_bg = [0.0_f32; 4];
                let mut portal_rim = [0.0_f32; 4];
                let mut below_portal_mouth = false;
                if portal_open > 0.02 {
                    let pdx = (pxf - portal_cx) / portal_rx;
                    let pdy = (pyf - portal_cy) / portal_ry;
                    let pd2 = pdx * pdx + pdy * pdy;
                    let pd = pd2.max(0.0).sqrt();
                    below_portal_mouth = cat_sink > 0.5 && pyf > portal_cy && pd2 > 1.0;
                    if pd < 1.04 {
                        let core_a = smoothstep(1.02, 0.90, pd) * portal_open.clamp(0.0, 1.0) * 0.96;
                        let sw = pd.clamp(0.0, 1.0);
                        let vc = lerp_rgb([0.02, 0.03, 0.09], [0.11, 0.13, 0.28], sw * sw);
                        portal_bg = [vc[0] * core_a, vc[1] * core_a, vc[2] * core_a, core_a];
                    }
                    if pyf >= portal_cy - 1.5 * s && (pd - 1.0).abs() < 0.20 {
                        let rim_a = smoothstep(0.20, 0.04, (pd - 1.0).abs()) * (0.88 * portal_open).clamp(0.0, 1.0);
                        portal_rim = [1.0 * rim_a, 0.94 * rim_a, 0.80 * rim_a, rim_a];
                    }
                }

                let mut cr = 0.0_f32;
                let mut cg = 0.0_f32;
                let mut cb = 0.0_f32;
                let mut ca = 0.0_f32;

                if !below_portal_mouth {
                    let sa = self.shadow_a[i];
                    cr = sh_col[0] * sa;
                    cg = sh_col[1] * sa;
                    cb = sh_col[2] * sa;
                    ca = sa;

                    let body = self.body_buf[i];
                    let ba = body[3];

                    if has_body
                        && ba < 0.995
                        && (x as i32) >= bx0
                        && (x as i32) <= bx1
                        && (y as i32) >= by0
                        && (y as i32) <= by1
                    {
                        let d = self.min_dist_to_solid(w, h, x as i32, y as i32, outline_rad);
                        if d <= outline_px + 1.0 {
                            let oa = smoothstep(outline_px + 0.7, outline_px - 0.7, d);
                            let inv = 1.0 - oa;
                            cr = out_col[0] * oa + cr * inv;
                            cg = out_col[1] * oa + cg * inv;
                            cb = out_col[2] * oa + cb * inv;
                            ca = oa + ca * inv;
                        }
                    }

                    if ba > 0.001 {
                        let inv = 1.0 - ba;
                        cr = body[0] + cr * inv;
                        cg = body[1] + cg * inv;
                        cb = body[2] + cb * inv;
                        ca = ba + ca * inv;
                    }
                }

                if portal_open > 0.02 {
                    // Layer: portal_bg -> cat/outline -> portal_rim
                    let inv_cat = 1.0 - ca;
                    cr += portal_bg[0] * inv_cat;
                    cg += portal_bg[1] * inv_cat;
                    cb += portal_bg[2] * inv_cat;
                    ca += portal_bg[3] * inv_cat;
                    if portal_rim[3] > 0.002 {
                        let inv_rim = 1.0 - portal_rim[3];
                        cr = portal_rim[0] + cr * inv_rim;
                        cg = portal_rim[1] + cg * inv_rim;
                        cb = portal_rim[2] + cb * inv_rim;
                        ca = portal_rim[3] + ca * inv_rim;
                    }
                }

                // Optional extra_fx overlays (strict premul over)
                if halo_str > 0.02 {
                    let rx = (16.5 * s).max(4.0);
                    let ry = (5.4 * s).max(2.0);
                    let dx = (pxf - halo_c.x) / rx;
                    let dy = (pyf - halo_c.y) / ry;
                    let ed = (dx * dx + dy * dy).sqrt();
                    let ring_px = if ed < 1e-4 {
                        rx.min(ry)
                    } else {
                        let g = ((dx / rx).powi(2) + (dy / ry).powi(2)).sqrt() + 1e-5;
                        (ed - 1.0).abs() * ed / g
                    };
                    if ring_px < 10.0 * s + 4.0 {
                        let rw = (2.0 * s).max(1.4);
                        let core = smoothstep(rw, rw * 0.25, ring_px);
                        let glow = (-ring_px / (5.5 * s).max(3.5)).exp() * 0.62;
                        let ha = ((core * 0.94 + glow) * halo_str).clamp(0.0, 1.0);
                        let hcol = lerp_rgb([1.0, 0.80, 0.26], [1.0, 0.98, 0.84], core * 0.85);
                        let inv = 1.0 - ha;
                        cr = hcol[0] * ha + cr * inv;
                        cg = hcol[1] * ha + cg * inv;
                        cb = hcol[2] * ha + cb * inv;
                        ca = ha + ca * inv;
                    }
                }

                if boom_str > 0.02 {
                    let dpx = pxf - boom_c.x;
                    let dpy = pyf - boom_c.y;
                    let dist = (dpx * dpx + dpy * dpy).sqrt();
                    let max_r = ((44.0 + (1.0 - boom_str) * 28.0) * s).max(18.0);
                    if dist < max_r * 1.15 {
                        let ang = dpy.atan2(dpx);
                        let sw = (0.5 + 0.5 * (ang * 8.0 + time_secs * 2.6).cos()).powi(3);
                        let ray_r = max_r * (0.48 + 0.52 * sw);
                        let star_a = smoothstep(ray_r, ray_r * 0.12, dist) * (0.42 + 0.58 * sw);
                        let ring_r = max_r * (0.35 + (1.0 - boom_str) * 0.55);
                        let ring_a = (-(dist - ring_r).abs() / (6.0 * s).max(3.0)).exp() * 0.72;
                        let bma = (star_a.max(ring_a) * 0.85 * boom_str).clamp(0.0, 1.0);
                        let t_col = (dist / max_r).clamp(0.0, 1.0);
                        let bcol = lerp_rgb([1.0, 0.96, 0.84], [1.0, 0.72, 0.76], t_col);
                        let inv = 1.0 - bma;
                        cr = bcol[0] * bma + cr * inv;
                        cg = bcol[1] * bma + cg * inv;
                        cb = bcol[2] * bma + cb * inv;
                        ca = bma + ca * inv;
                    }
                }

                if ca > 1e-4 {
                    pack_pixel(out, i * 4, cr, cg, cb, ca, format);
                }
            }
        }

        // 5. Optional 3D bone wireframe overlay (drawn directly on top of packed pixels, premul safe)
        if show_bones {
            self.draw_bones_overlay(out, w, h, rig, s, format, &project);
        }
    }

    fn rasterize_shadow_ellipse(
        &mut self,
        w: usize,
        h: usize,
        center: Vec2,
        rx: f32,
        ry: f32,
        alpha: f32,
    ) {
        let pad_x = (rx * 1.45).ceil() as i32;
        let pad_y = (ry * 1.45).ceil() as i32;
        let x0 = (center.x as i32 - pad_x).clamp(0, w as i32 - 1);
        let x1 = (center.x as i32 + pad_x).clamp(0, w as i32 - 1);
        let y0 = (center.y as i32 - pad_y).clamp(0, h as i32 - 1);
        let y1 = (center.y as i32 + pad_y).clamp(0, h as i32 - 1);
        let inv_rx = 1.0 / rx;
        let inv_ry = 1.0 / ry;
        for y in y0..=y1 {
            let dy = (y as f32 + 0.5 - center.y) * inv_ry;
            let dy2 = dy * dy;
            let row = y as usize * w;
            for x in x0..=x1 {
                let dx = (x as f32 + 0.5 - center.x) * inv_rx;
                let d2 = dx * dx + dy2;
                if d2 < 1.95 {
                    let a = (-d2 * 2.15).exp() * alpha;
                    let slot = &mut self.shadow_a[row + x as usize];
                    if a > *slot {
                        *slot = a;
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn rasterize_primitive(
        &mut self,
        w: usize,
        h: usize,
        prim: DrawPrimitive,
        is_siamese: bool,
        night_warmth: f32,
        min_x: &mut i32,
        min_y: &mut i32,
        max_x: &mut i32,
        max_y: &mut i32,
    ) {
        let (x0, y0, x1, y1) = match prim.kind {
            PrimitiveKind::Capsule { a, b, ra, rb } => {
                let pad = ra.max(rb) + 2.0;
                (
                    (a.x.min(b.x) - pad).floor() as i32,
                    (a.y.min(b.y) - pad).floor() as i32,
                    (a.x.max(b.x) + pad).ceil() as i32,
                    (a.y.max(b.y) + pad).ceil() as i32,
                )
            }
            PrimitiveKind::Ellipse { center, rx, ry } => (
                (center.x - rx - 2.0).floor() as i32,
                (center.y - ry - 2.0).floor() as i32,
                (center.x + rx + 2.0).ceil() as i32,
                (center.y + ry + 2.0).ceil() as i32,
            ),
        };

        let x0 = x0.clamp(0, w as i32 - 1);
        let y0 = y0.clamp(0, h as i32 - 1);
        let x1 = x1.clamp(0, w as i32 - 1);
        let y1 = y1.clamp(0, h as i32 - 1);
        if x0 > x1 || y0 > y1 {
            return;
        }

        for y in y0..=y1 {
            let py = y as f32 + 0.5;
            let row = y as usize * w;
            for x in x0..=x1 {
                let px = x as f32 + 0.5;
                let (cov, nx, ny, edge_t) = match prim.kind {
                    PrimitiveKind::Capsule { a, b, ra, rb } => {
                        let pa = Vec2::new(px - a.x, py - a.y);
                        let ba = b - a;
                        let l2 = ba.length_squared();
                        let h_t = if l2 > 1e-4 {
                            (pa.dot(ba) / l2).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        let diff = pa - ba * h_t;
                        let r = (ra + (rb - ra) * h_t).max(0.5);
                        let d = diff.length();
                        let c = smoothstep(r + 0.85, r - 0.85, d);
                        let norm = if r > 1e-4 { diff / r } else { Vec2::ZERO };
                        (c, norm.x.clamp(-1.0, 1.0), norm.y.clamp(-1.0, 1.0), (d / r).clamp(0.0, 1.0))
                    }
                    PrimitiveKind::Ellipse { center, rx, ry } => {
                        let rx = rx.max(0.5);
                        let ry = ry.max(0.5);
                        let dx = (px - center.x) / rx;
                        let dy = (py - center.y) / ry;
                        let d = (dx * dx + dy * dy).sqrt();
                        let aa = 0.85 / rx.min(ry);
                        let c = smoothstep(1.0 + aa, 1.0 - aa, d);
                        (c, dx.clamp(-1.0, 1.0), dy.clamp(-1.0, 1.0), d.clamp(0.0, 1.0))
                    }
                };

                if cov <= 0.002 {
                    continue;
                }
                if x < *min_x {
                    *min_x = x;
                }
                if x > *max_x {
                    *max_x = x;
                }
                if y < *min_y {
                    *min_y = y;
                }
                if y > *max_y {
                    *max_y = y;
                }

                // Soft pseudo-3D matte plush lighting (top-left key + Fresnel rim)
                let nz = (1.0 - (nx * nx + ny * ny).min(1.0)).sqrt();
                let ndl = (-0.42 * nx - 0.65 * ny + 0.62 * nz).clamp(0.0, 1.0);
                let shade = 0.72 + ndl * 0.28;
                let rim = (1.0 - nz).powf(2.4) * 0.24;

                let mut col = prim.base_rgb;
                if prim.is_head && is_siamese {
                    // Siamese seal-point face mask centered slightly low on the head
                    let mask = smoothstep(0.76, 0.22, ((nx * 0.95).powi(2) + (ny - 0.08).powi(2)).sqrt());
                    col = lerp_rgb(col, [0.20, 0.145, 0.115], mask * 0.88);
                } else if prim.is_head && !is_siamese {
                    // Subtle smoky tabby forehead stripes & lighter muzzle
                    let muzzle = smoothstep(0.45, 0.12, (nx * nx * 0.8 + (ny - 0.34).powi(2)).sqrt());
                    col = lerp_rgb(col, [0.38, 0.39, 0.42], muzzle * 0.45);
                }

                let mut r = col[0] * shade + prim.rim_rgb[0] * rim;
                let mut g = col[1] * shade + prim.rim_rgb[1] * rim;
                let mut b = col[2] * shade + prim.rim_rgb[2] * rim;

                if night_warmth > 0.01 {
                    let lamp = (edge_t * 0.35 + (nx * 0.5 + 0.5) * 0.25) * night_warmth;
                    r = (r * (1.0 + 0.03 * night_warmth) + 0.24 * lamp).min(1.0);
                    g = (g * (1.0 - 0.03 * night_warmth) + 0.17 * lamp).min(1.0);
                    b = (b * (1.0 - 0.10 * night_warmth) + 0.09 * lamp).min(1.0);
                }

                r = r.clamp(0.0, 1.0);
                g = g.clamp(0.0, 1.0);
                b = b.clamp(0.0, 1.0);

                // Premultiplied Porter-Duff over into body_buf
                let dst = &mut self.body_buf[row + x as usize];
                let inv = 1.0 - cov;
                dst[0] = r * cov + dst[0] * inv;
                dst[1] = g * cov + dst[1] * inv;
                dst[2] = b * cov + dst[2] * inv;
                dst[3] = cov + dst[3] * inv;
            }
        }
    }

    fn rasterize_face(
        &mut self,
        w: usize,
        h: usize,
        rig: &CatRig3D,
        s: f32,
        project: &dyn Fn(Vec3) -> (Vec2, f32),
    ) {
        let is_siamese = rig.skin == CatSkin::Siamese;
        let hsq = rig.head_squash.clamp(0.0, 1.0);
        let head_center = rig.head_pos - rig.head_up * (hsq * 2.0);

        let eye_l_dir = (rig.head_fwd * 0.91 + rig.head_right * 0.42).normalize_or_zero();
        let eye_r_dir = (rig.head_fwd * 0.91 - rig.head_right * 0.42).normalize_or_zero();
        let view_dir = Vec3::new(0.0, CAMERA_ELEV_RAD.sin(), CAMERA_ELEV_RAD.cos());
        let eye_l_vis = eye_l_dir.dot(view_dir) > 0.14;
        let eye_r_vis = eye_r_dir.dot(view_dir) > 0.14;

        let eye_l_w = head_center + rig.head_fwd * 17.5 + rig.head_right * 8.2 + rig.head_up * 1.4;
        let eye_r_w = head_center + rig.head_fwd * 17.5 - rig.head_right * 8.2 + rig.head_up * 1.4;
        let (eye_l, _) = project(eye_l_w);
        let (eye_r, _) = project(eye_r_w);

        let iris_col = if is_siamese {
            [0.44, 0.78, 0.98]
        } else {
            [0.84, 0.90, 0.38]
        };
        let pupil_col = if is_siamese {
            [0.03, 0.05, 0.10]
        } else {
            [0.04, 0.045, 0.055]
        };
        let lid_col = if is_siamese {
            [0.14, 0.09, 0.07]
        } else {
            [0.86, 0.90, 0.48]
        };

        let eye_r_px = (4.6 * s).max(1.8);
        let eye_open = rig.eye_open.clamp(0.0, 1.0);
        let eye_happy = rig.eye_happy.clamp(0.0, 1.0);
        let eye_dizzy = rig.eye_dizzy.clamp(0.0, 1.0);

        if rig.accessory == CatAccessory::Sunglasses {
            for (ec, vis) in [(eye_l, eye_l_vis), (eye_r, eye_r_vis)] {
                if !vis {
                    continue;
                }
                self.paint_disc(w, h, ec, eye_r_px * 1.32, eye_r_px * 1.04, [0.06, 0.08, 0.12], 0.98);
                self.paint_disc_clipped(
                    w,
                    h,
                    ec + Vec2::new(-1.5 * s, -1.2 * s),
                    eye_r_px * 0.42,
                    eye_r_px * 0.22,
                    ec,
                    eye_r_px * 1.25,
                    eye_r_px * 0.98,
                    [0.52, 0.72, 0.92],
                    0.75,
                );
            }
        } else {
            for (ec, vis) in [(eye_l, eye_l_vis), (eye_r, eye_r_vis)] {
                if !vis {
                    continue;
                }
                if eye_dizzy > 0.4 {
                    self.paint_disc(w, h, ec, eye_r_px, eye_r_px, [0.96, 0.78, 0.26], 0.95);
                    self.paint_disc(w, h, ec, eye_r_px * 0.45, eye_r_px * 0.45, [0.16, 0.11, 0.08], 0.95);
                } else if eye_happy > 0.45 || eye_open < 0.20 {
                    self.paint_disc(w, h, ec, eye_r_px * 0.95, (1.25 * s).max(0.9), lid_col, 0.95);
                } else {
                    let ry = eye_r_px * eye_open.clamp(0.32, 1.0);
                    self.paint_disc(w, h, ec, eye_r_px + 0.7, ry + 0.7, [0.05, 0.04, 0.05], 0.75);
                    self.paint_disc(w, h, ec, eye_r_px, ry, iris_col, 0.98);
                    let pd = rig.pupil_dilate.clamp(0.0, 1.0);
                    let slit_t = smoothstep(0.20, 0.88, pd);
                    let look_off = Vec2::new(rig.eye_look.x * 1.8 * s, -rig.eye_look.y * 1.4 * s);
                    let prx = eye_r_px * (0.24 + 0.50 * slit_t);
                    let pry = ry * (0.58 + 0.18 * slit_t);
                    self.paint_disc_clipped(w, h, ec + look_off, prx, pry, ec, eye_r_px, ry, pupil_col, 0.98);
                    // Glossy catchlight star clipped cleanly inside iris
                    self.paint_disc_clipped(
                        w,
                        h,
                        ec + look_off + Vec2::new(-1.3 * s, -1.3 * s),
                        (1.35 * s).max(0.8),
                        (1.35 * s).max(0.8),
                        ec,
                        eye_r_px,
                        ry,
                        [1.0, 1.0, 1.0],
                        0.96,
                    );
                }
            }

            // DeskMew 2.0 Scholar Glasses: crisp hollow frames + nose bridge (zero eye occlusion!)
            if rig.accessory == CatAccessory::Glasses {
                let frame_col = if is_siamese {
                    [0.08, 0.09, 0.11]
                } else {
                    [0.24, 0.26, 0.30]
                };
                let ring_r = eye_r_px * 1.24;
                let ring_w = (1.15 * s).max(1.0);
                for (ec, vis) in [(eye_l, eye_l_vis), (eye_r, eye_r_vis)] {
                    if vis {
                        self.paint_ring(w, h, ec, ring_r, ring_w, frame_col, 0.96);
                    }
                }
                if eye_l_vis && eye_r_vis {
                    let bridge_c = (eye_l + eye_r) * 0.5 + Vec2::new(0.0, -0.7 * s);
                    let span = ((eye_l.x - eye_r.x).abs() * 0.5 - ring_r * 0.78).max(1.2 * s);
                    self.paint_disc(w, h, bridge_c, span, (0.85 * s).max(0.75), frame_col, 0.95);
                }
            }
        }

        // Tiny feline nose & optional open mouth / dried fish
        let (nose_p, _) = project(head_center + rig.head_fwd * 18.8 - rig.head_up * 3.8);
        let nose_col = if is_siamese {
            [0.16, 0.11, 0.10]
        } else {
            [0.10, 0.095, 0.105]
        };
        self.paint_disc(w, h, nose_p, (2.0 * s).max(1.1), (1.3 * s).max(0.9), nose_col, 0.95);

        if rig.mouth_open > 0.15 {
            let (mouth_p, _) = project(head_center + rig.head_fwd * 18.4 - rig.head_up * 6.6);
            self.paint_disc(
                w,
                h,
                mouth_p,
                (2.4 + rig.mouth_open * 1.4) * s,
                (1.4 + rig.mouth_open * 2.2) * s,
                [0.88, 0.42, 0.48],
                0.92,
            );
        }

        if rig.mouth_fish > 0.08 {
            let fs = (0.35 + 0.65 * rig.mouth_fish.clamp(0.0, 1.0)) * s;
            let (fish_p, _) = project(head_center + rig.head_fwd * 20.5 - rig.head_up * 7.0);
            self.paint_disc(w, h, fish_p, 7.2 * fs, 2.8 * fs, [0.96, 0.72, 0.28], 0.98);
            self.paint_disc(
                w,
                h,
                fish_p - Vec2::new(6.8 * fs, 0.0),
                2.8 * fs,
                3.2 * fs,
                [0.88, 0.54, 0.18],
                0.95,
            );
        }
    }

    fn paint_disc(
        &mut self,
        w: usize,
        h: usize,
        center: Vec2,
        rx: f32,
        ry: f32,
        rgb: [f32; 3],
        alpha: f32,
    ) {
        self.paint_disc_clipped(w, h, center, rx, ry, center, rx + 2.0, ry + 2.0, rgb, alpha);
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_disc_clipped(
        &mut self,
        w: usize,
        h: usize,
        center: Vec2,
        rx: f32,
        ry: f32,
        clip_center: Vec2,
        clip_rx: f32,
        clip_ry: f32,
        rgb: [f32; 3],
        alpha: f32,
    ) {
        let rx = rx.max(0.5);
        let ry = ry.max(0.5);
        let clip_rx = clip_rx.max(0.5);
        let clip_ry = clip_ry.max(0.5);
        let x0 = (center.x - rx - 1.5).floor() as i32;
        let x1 = (center.x + rx + 1.5).ceil() as i32;
        let y0 = (center.y - ry - 1.5).floor() as i32;
        let y1 = (center.y + ry + 1.5).ceil() as i32;
        let x0 = x0.clamp(0, w as i32 - 1);
        let x1 = x1.clamp(0, w as i32 - 1);
        let y0 = y0.clamp(0, h as i32 - 1);
        let y1 = y1.clamp(0, h as i32 - 1);
        let aa = 0.85 / rx.min(ry);
        for y in y0..=y1 {
            let py = y as f32 + 0.5;
            let dy = (py - center.y) / ry;
            let cdy = (py - clip_center.y) / clip_ry;
            let row = y as usize * w;
            for x in x0..=x1 {
                let px = x as f32 + 0.5;
                let cdx = (px - clip_center.x) / clip_rx;
                let cd = (cdx * cdx + cdy * cdy).sqrt();
                if cd > 1.05 {
                    continue;
                }
                let dx = (px - center.x) / rx;
                let d = (dx * dx + dy * dy).sqrt();
                let clip_cov = smoothstep(1.04, 0.94, cd);
                let cov = smoothstep(1.0 + aa, 1.0 - aa, d) * clip_cov * alpha;
                if cov > 0.002 {
                    let dst = &mut self.body_buf[row + x as usize];
                    let inv = 1.0 - cov;
                    dst[0] = rgb[0] * cov + dst[0] * inv;
                    dst[1] = rgb[1] * cov + dst[1] * inv;
                    dst[2] = rgb[2] * cov + dst[2] * inv;
                    dst[3] = cov + dst[3] * inv;
                }
            }
        }
    }

    fn paint_ring(
        &mut self,
        w: usize,
        h: usize,
        center: Vec2,
        radius: f32,
        half_width: f32,
        rgb: [f32; 3],
        alpha: f32,
    ) {
        let r = radius.max(1.0);
        let hw = half_width.max(0.6);
        let outer = r + hw + 1.5;
        let x0 = (center.x - outer).floor().clamp(0.0, w as f32 - 1.0) as i32;
        let x1 = (center.x + outer).ceil().clamp(0.0, w as f32 - 1.0) as i32;
        let y0 = (center.y - outer).floor().clamp(0.0, h as f32 - 1.0) as i32;
        let y1 = (center.y + outer).ceil().clamp(0.0, h as f32 - 1.0) as i32;
        for y in y0..=y1 {
            let py = y as f32 + 0.5;
            let row = y as usize * w;
            for x in x0..=x1 {
                let px = x as f32 + 0.5;
                let dist = ((px - center.x).powi(2) + (py - center.y).powi(2)).sqrt();
                let ring_d = (dist - r).abs();
                if ring_d > hw + 1.0 {
                    continue;
                }
                let cov = smoothstep(hw + 0.7, (hw - 0.55).max(0.0), ring_d) * alpha;
                if cov > 0.002 {
                    let dst = &mut self.body_buf[row + x as usize];
                    let inv = 1.0 - cov;
                    dst[0] = rgb[0] * cov + dst[0] * inv;
                    dst[1] = rgb[1] * cov + dst[1] * inv;
                    dst[2] = rgb[2] * cov + dst[2] * inv;
                    dst[3] = cov + dst[3] * inv;
                }
            }
        }
    }

    fn min_dist_to_solid(&self, w: usize, h: usize, cx: i32, cy: i32, rad: i32) -> f32 {
        let mut best_d2 = (rad * rad + 4) as f32;
        let y0 = (cy - rad).max(0);
        let y1 = (cy + rad).min(h as i32 - 1);
        let x0 = (cx - rad).max(0);
        let x1 = (cx + rad).min(w as i32 - 1);
        for y in y0..=y1 {
            let dy = (y - cy) as f32;
            let dy2 = dy * dy;
            if dy2 >= best_d2 {
                continue;
            }
            let row = y as usize * w;
            for x in x0..=x1 {
                if self.body_buf[row + x as usize][3] > 0.48 {
                    let dx = (x - cx) as f32;
                    let d2 = dx * dx + dy2;
                    if d2 < best_d2 {
                        best_d2 = d2;
                    }
                }
            }
        }
        best_d2.sqrt()
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_bones_overlay(
        &self,
        out: &mut [u8],
        w: usize,
        h: usize,
        rig: &CatRig3D,
        s: f32,
        format: PixelFormat,
        project: &dyn Fn(Vec3) -> (Vec2, f32),
    ) {
        let lw = (1.15 * s).max(0.85);
        let jr = (2.3 * s).max(1.85);
        let cyan = [0.18, 0.92, 1.00];
        let gold = [1.00, 0.78, 0.24];
        let mint = [0.36, 0.98, 0.76];
        let coral = [1.00, 0.56, 0.72];

        // Spine
        for i in 0..(SPINE_COUNT - 1) {
            let (a, _) = project(rig.spine[i]);
            let (b, _) = project(rig.spine[i + 1]);
            draw_segment_premul(out, w, h, a, b, lw, cyan, format);
            draw_joint_premul(out, w, h, a, jr, cyan, format);
        }
        let (neck_p, _) = project(rig.spine[SPINE_COUNT - 1]);
        let (head_p, _) = project(rig.head_pos);
        draw_segment_premul(out, w, h, neck_p, head_p, lw, cyan, format);
        draw_joint_premul(out, w, h, neck_p, jr, cyan, format);

        // Tail
        for i in 0..(TAIL_COUNT - 1) {
            let (a, _) = project(rig.tail[i]);
            let (b, _) = project(rig.tail[i + 1]);
            draw_segment_premul(out, w, h, a, b, lw * 0.9, mint, format);
            draw_joint_premul(out, w, h, a, jr * 0.78, mint, format);
        }
        let (tail_tip, _) = project(rig.tail[TAIL_COUNT - 1]);
        draw_joint_premul(out, w, h, tail_tip, jr * 0.85, mint, format);

        // 4 IK limbs
        for limb in [rig.leg_fl, rig.leg_fr, rig.leg_bl, rig.leg_br] {
            let (r, _) = project(limb.root);
            let (m, _) = project(limb.mid);
            let (f, _) = project(limb.foot);
            draw_segment_premul(out, w, h, r, m, lw, gold, format);
            draw_segment_premul(out, w, h, m, f, lw, gold, format);
            draw_joint_premul(out, w, h, r, jr * 0.9, gold, format);
            draw_joint_premul(out, w, h, m, jr * 0.9, gold, format);
            draw_joint_premul(out, w, h, f, jr, gold, format);
        }

        // Head & ears
        draw_joint_premul(out, w, h, head_p, jr * 1.15, coral, format);
        for ear in [rig.ear_l, rig.ear_r] {
            let (eb, _) = project(ear.base);
            let (et, _) = project(ear.tip);
            draw_segment_premul(out, w, h, head_p, eb, lw * 0.9, coral, format);
            draw_segment_premul(out, w, h, eb, et, lw * 0.9, coral, format);
            draw_joint_premul(out, w, h, eb, jr * 0.82, coral, format);
            draw_joint_premul(out, w, h, et, jr * 0.9, coral, format);
        }
    }
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let denom = edge1 - edge0;
    if denom.abs() < 1e-6 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / denom).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn lerp_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

#[inline]
fn pack_pixel(
    out: &mut [u8],
    offset: usize,
    cr: f32,
    cg: f32,
    cb: f32,
    ca: f32,
    format: PixelFormat,
) {
    let a = (ca.clamp(0.0, 1.0) * 255.0).round() as u8;
    let r = ((cr.clamp(0.0, 1.0) * 255.0).round() as u8).min(a);
    let g = ((cg.clamp(0.0, 1.0) * 255.0).round() as u8).min(a);
    let b = ((cb.clamp(0.0, 1.0) * 255.0).round() as u8).min(a);
    match format {
        PixelFormat::Rgba8Premul => {
            out[offset] = r;
            out[offset + 1] = g;
            out[offset + 2] = b;
            out[offset + 3] = a;
        }
        PixelFormat::Bgra8Premul => {
            out[offset] = b;
            out[offset + 1] = g;
            out[offset + 2] = r;
            out[offset + 3] = a;
        }
    }
}

fn blend_premul_pixel(
    out: &mut [u8],
    offset: usize,
    top_rgb: [f32; 3],
    top_a: f32,
    format: PixelFormat,
) {
    let ta = top_a.clamp(0.0, 1.0);
    if ta <= 0.001 {
        return;
    }
    let (dr, dg, db, da) = match format {
        PixelFormat::Rgba8Premul => (
            out[offset] as f32 / 255.0,
            out[offset + 1] as f32 / 255.0,
            out[offset + 2] as f32 / 255.0,
            out[offset + 3] as f32 / 255.0,
        ),
        PixelFormat::Bgra8Premul => (
            out[offset + 2] as f32 / 255.0,
            out[offset + 1] as f32 / 255.0,
            out[offset] as f32 / 255.0,
            out[offset + 3] as f32 / 255.0,
        ),
    };
    let inv = 1.0 - ta;
    let cr = top_rgb[0] * ta + dr * inv;
    let cg = top_rgb[1] * ta + dg * inv;
    let cb = top_rgb[2] * ta + db * inv;
    let ca = ta + da * inv;
    pack_pixel(out, offset, cr, cg, cb, ca, format);
}

#[allow(clippy::too_many_arguments)]
fn draw_segment_premul(
    out: &mut [u8],
    w: usize,
    h: usize,
    a: Vec2,
    b: Vec2,
    half_w: f32,
    rgb: [f32; 3],
    format: PixelFormat,
) {
    let pad = half_w + 2.2;
    let x0 = (a.x.min(b.x) - pad).floor() as i32;
    let x1 = (a.x.max(b.x) + pad).ceil() as i32;
    let y0 = (a.y.min(b.y) - pad).floor() as i32;
    let y1 = (a.y.max(b.y) + pad).ceil() as i32;
    let x0 = x0.clamp(0, w as i32 - 1);
    let x1 = x1.clamp(0, w as i32 - 1);
    let y0 = y0.clamp(0, h as i32 - 1);
    let y1 = y1.clamp(0, h as i32 - 1);
    let ba = b - a;
    let l2 = ba.length_squared();
    for y in y0..=y1 {
        let py = y as f32 + 0.5;
        let row = y as usize * w;
        for x in x0..=x1 {
            let px = x as f32 + 0.5;
            let pa = Vec2::new(px - a.x, py - a.y);
            let t = if l2 > 1e-4 {
                (pa.dot(ba) / l2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let d = (pa - ba * t).length();
            if d < half_w + 1.8 {
                let halo = smoothstep(half_w + 1.7, half_w + 0.4, d) * 0.55;
                let line = smoothstep(half_w + 0.55, half_w - 0.35, d) * 0.92;
                let off = (row + x as usize) * 4;
                if halo > 0.01 {
                    blend_premul_pixel(out, off, [0.04, 0.08, 0.14], halo, format);
                }
                if line > 0.01 {
                    blend_premul_pixel(out, off, rgb, line, format);
                }
            }
        }
    }
}

fn draw_joint_premul(
    out: &mut [u8],
    w: usize,
    h: usize,
    center: Vec2,
    radius: f32,
    rgb: [f32; 3],
    format: PixelFormat,
) {
    let pad = radius + 2.0;
    let x0 = (center.x - pad).floor() as i32;
    let x1 = (center.x + pad).ceil() as i32;
    let y0 = (center.y - pad).floor() as i32;
    let y1 = (center.y + pad).ceil() as i32;
    let x0 = x0.clamp(0, w as i32 - 1);
    let x1 = x1.clamp(0, w as i32 - 1);
    let y0 = y0.clamp(0, h as i32 - 1);
    let y1 = y1.clamp(0, h as i32 - 1);
    for y in y0..=y1 {
        let dy = y as f32 + 0.5 - center.y;
        let row = y as usize * w;
        for x in x0..=x1 {
            let dx = x as f32 + 0.5 - center.x;
            let d = (dx * dx + dy * dy).sqrt();
            if d < radius + 1.6 {
                let off = (row + x as usize) * 4;
                let halo = smoothstep(radius + 1.5, radius + 0.3, d) * 0.65;
                let dot = smoothstep(radius + 0.45, radius - 0.35, d) * 0.96;
                let core = smoothstep(radius * 0.55, radius * 0.15, d) * 0.85;
                if halo > 0.01 {
                    blend_premul_pixel(out, off, [0.04, 0.08, 0.14], halo, format);
                }
                if dot > 0.01 {
                    blend_premul_pixel(out, off, rgb, dot, format);
                }
                if core > 0.01 {
                    blend_premul_pixel(out, off, [1.0, 1.0, 1.0], core, format);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_strict_premul(buf: &[u8]) -> usize {
        assert_eq!(buf.len() % 4, 0);
        let mut visible = 0usize;
        for (i, px) in buf.chunks_exact(4).enumerate() {
            let a = px[3];
            assert!(
                px[0] <= a && px[1] <= a && px[2] <= a,
                "premul violation at pixel {i}: {:?}",
                px
            );
            if a > 0 {
                visible += 1;
            }
        }
        visible
    }

    #[test]
    fn renders_both_skins_premul_rgba_and_bgra() {
        let mut cpu = CpuFallbackRenderer::new();
        for skin in CatSkin::all() {
            let rig = CatRig3D::default_for(skin);
            let center = Vec2::new(96.0, 132.0);
            let rgba = cpu.render_rgba(&rig, 192, 192, center, 1.0, 0.5, RenderExtraFx::default());
            let bgra = cpu.render_bgra(&rig, 192, 192, center, 1.0, 0.5, RenderExtraFx::default());
            assert_eq!(rgba.len(), 192 * 192 * 4);
            assert_eq!(bgra.len(), 192 * 192 * 4);
            assert!(assert_strict_premul(&rgba) > 500);
            assert!(assert_strict_premul(&bgra) > 500);
            for (p_r, p_b) in rgba.chunks_exact(4).zip(bgra.chunks_exact(4)) {
                assert_eq!(p_r[0], p_b[2]);
                assert_eq!(p_r[1], p_b[1]);
                assert_eq!(p_r[2], p_b[0]);
                assert_eq!(p_r[3], p_b[3]);
            }
        }
    }

    #[test]
    fn extra_fx_overlays_maintain_premul_invariant() {
        let mut cpu = CpuFallbackRenderer::new();
        let rig = CatRig3D::default_for(CatSkin::SmokyTabby);
        let fx = RenderExtraFx {
            show_bones: true,
            angel_halo: 0.9,
            paper_boom: 0.75,
            paper_flutter: 0.5,
        };
        let bgra = cpu.render_bgra(&rig, 192, 192, Vec2::new(96.0, 132.0), 1.0, 1.25, fx);
        assert!(assert_strict_premul(&bgra) > 800);
    }

    #[test]
    fn glasses_portal_liquid_and_side_profile_maintain_premul_and_render() {
        let mut cpu = CpuFallbackRenderer::new();
        let center = Vec2::new(96.0, 132.0);
        let mut plain = CatRig3D::default_for(CatSkin::Siamese);
        plain.accessory = CatAccessory::None;
        let plain_buf = cpu.render_rgba(&plain, 192, 192, center, 1.0, 0.5, RenderExtraFx::default());

        let mut glasses = plain.clone();
        glasses.accessory = CatAccessory::Glasses;
        let glasses_buf =
            cpu.render_rgba(&glasses, 192, 192, center, 1.0, 0.5, RenderExtraFx::default());
        assert!(assert_strict_premul(&glasses_buf) > 500);
        let diff_px = plain_buf
            .chunks_exact(4)
            .zip(glasses_buf.chunks_exact(4))
            .filter(|(a, b)| a != b)
            .count();
        assert!(
            diff_px > 40,
            "CPU fallback Glasses must visibly alter face pixels, got diff_px={diff_px}"
        );

        let mut portal = CatRig3D::default_for(CatSkin::SmokyTabby);
        portal.portal_open = 0.95;
        portal.cat_sink = 14.0;
        let portal_buf =
            cpu.render_rgba(&portal, 192, 192, center, 1.0, 0.8, RenderExtraFx::default());
        assert!(assert_strict_premul(&portal_buf) > 400);

        let mut liquid = CatRig3D::default_for(CatSkin::Siamese);
        liquid.liquid_melt = 0.90;
        let liquid_buf =
            cpu.render_rgba(&liquid, 192, 192, center, 1.0, 0.8, RenderExtraFx::default());
        assert!(assert_strict_premul(&liquid_buf) > 500);
    }
}
