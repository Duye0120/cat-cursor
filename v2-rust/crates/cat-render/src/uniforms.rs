//! Std140 / 16-byte-aligned GPU uniform buffer for `cat_sdf.wgsl`.

use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};

use cat_core::{CatRig3D, SPINE_COUNT, TAIL_COUNT};

#[inline]
fn v4(v: Vec3, w: f32) -> [f32; 4] {
    [v.x, v.y, v.z, w]
}

/// Optional per-frame extra visual overlays / effects passed to `cat_sdf.wgsl`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RenderExtraFx {
    /// Overlay 3D skeleton wireframe (7-seg spine, 4 IK limbs, 14-seg tail, head & ears).
    pub show_bones: bool,
    /// Floating warm golden angel halo above the cat's head during revival (`0.0..=1.0`).
    pub angel_halo: f32,
    /// Creamy pink-gold starburst flash around the cat on paper-crush landing (`0.0..=1.0`).
    pub paper_boom: f32,
    /// Gentle paper-flutter tilt/sway shimmer while floating (`0.0..=1.0`).
    pub paper_flutter: f32,
}

impl RenderExtraFx {
    #[inline]
    pub fn to_vec4(self) -> [f32; 4] {
        [
            if self.show_bones { 1.0 } else { 0.0 },
            self.angel_halo.clamp(0.0, 1.0),
            self.paper_boom.clamp(0.0, 1.0),
            self.paper_flutter.clamp(0.0, 1.0),
        ]
    }
}

/// Complete per-frame skeletal & rendering uniforms uploaded via `Queue::write_buffer`.
/// Every field is `[f32; 4]` so WGSL `uniform` layout matches Rust 1:1 with zero padding ambiguity.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct CatUniforms {
    /// 7-segment liquid spine: `.xyz` = position, `.w` = radius.
    pub spine: [[f32; 4]; SPINE_COUNT],
    /// 14-segment damped spring tail: `.xyz` = position, `.w` = radius.
    pub tail: [[f32; 4]; TAIL_COUNT],

    pub head_pos_s: [f32; 4], // xyz = pos, w = head_scale
    pub head_right: [f32; 4], // xyz = right, w = skin_id (0=Siamese, 1=SmokyTabby)
    pub head_up: [f32; 4],    // xyz = up, w = head_squash
    pub head_fwd: [f32; 4],   // xyz = fwd, w = purr_vib

    pub body_right: [f32; 4], // xyz = right, w = eye_open
    pub body_up: [f32; 4],    // xyz = up, w = eye_happy
    pub body_fwd: [f32; 4],   // xyz = fwd, w = pupil_dilate

    pub ear_l_base: [f32; 4], // xyz = base, w = fold
    pub ear_l_tip: [f32; 4],  // xyz = tip, w = mouth_open
    pub ear_r_base: [f32; 4], // xyz = base, w = fold
    pub ear_r_tip: [f32; 4],  // xyz = tip, w = tongue_out

    pub leg_fl_root: [f32; 4],
    pub leg_fl_mid: [f32; 4],
    pub leg_fl_foot: [f32; 4], // w = paw_spread

    pub leg_fr_root: [f32; 4],
    pub leg_fr_mid: [f32; 4],
    pub leg_fr_foot: [f32; 4], // w = paw_spread

    pub leg_bl_root: [f32; 4],
    pub leg_bl_mid: [f32; 4],
    pub leg_bl_foot: [f32; 4], // w = paw_spread

    pub leg_br_root: [f32; 4],
    pub leg_br_mid: [f32; 4],
    pub leg_br_foot: [f32; 4], // w = paw_spread

    pub bound_center_r: [f32; 4], // xyz = bound_center, w = bound_radius
    pub eye_params: [f32; 4],     // xy = eye_look, z = shadow_alpha, w = shadow_scale
    pub view_params: [f32; 4],    // x = width, y = height, z = center_x, w = center_y
    pub render_params: [f32; 4],  // x = scale, y = outline_world (3.65), z = time_secs, w = tail_segs (13)
    pub acc_params: [f32; 4],     // x = accessory_id (0..7), y = mouth_fish (0..1), z = eye_dizzy (0..1), w = rain_umbrella (0..1)
    pub fx_params: [f32; 4],      // x = liquid_melt (0..1), y = night_warmth (0..1), z = portal_open (0..1.15), w = cat_sink (px)
    pub extra_fx: [f32; 4],       // x = show_bones (0/1), y = angel_halo (0..1), z = paper_boom (0..1), w = paper_flutter (0..1)
}

// Compile-time layout assertions guaranteeing exact 16-byte std140 alignment (51 * 16 = 816 bytes).
const _: () = {
    let expected = (SPINE_COUNT + TAIL_COUNT + 7 + 4 + 12 + 7) * 16;
    assert!(core::mem::size_of::<CatUniforms>() == expected);
    assert!(core::mem::size_of::<CatUniforms>() == 816);
    assert!(core::mem::size_of::<CatUniforms>() % 16 == 0);
    assert!(core::mem::align_of::<CatUniforms>() <= 16);
};

impl CatUniforms {
    pub fn from_rig(
        rig: &CatRig3D,
        width: u32,
        height: u32,
        center: Vec2,
        scale: f32,
        time_secs: f32,
    ) -> Self {
        Self::from_rig_with_fx(
            rig,
            width,
            height,
            center,
            scale,
            time_secs,
            RenderExtraFx::default(),
        )
    }

    pub fn from_rig_with_fx(
        rig: &CatRig3D,
        width: u32,
        height: u32,
        center: Vec2,
        scale: f32,
        time_secs: f32,
        extra_fx: RenderExtraFx,
    ) -> Self {
        let m = cat_core::BreedMetrics::for_skin(rig.skin);
        let mut spine = [[0.0; 4]; SPINE_COUNT];
        for i in 0..SPINE_COUNT {
            spine[i] = v4(rig.spine[i], rig.spine_r[i]);
        }
        let mut tail = [[0.0; 4]; TAIL_COUNT];
        for i in 0..TAIL_COUNT {
            tail[i] = v4(rig.tail[i], rig.tail_r[i]);
        }
        Self {
            spine,
            tail,
            head_pos_s: v4(rig.head_pos, m.head_scale),
            head_right: v4(rig.head_right, rig.skin.id() as f32),
            head_up: v4(rig.head_up, rig.head_squash),
            head_fwd: v4(rig.head_fwd, rig.purr_vib),
            body_right: v4(rig.body_right, rig.eye_open),
            body_up: v4(rig.body_up, rig.eye_happy),
            body_fwd: v4(rig.body_fwd, rig.pupil_dilate),
            ear_l_base: v4(rig.ear_l.base, rig.ear_l.fold),
            ear_l_tip: v4(rig.ear_l.tip, rig.mouth_open),
            ear_r_base: v4(rig.ear_r.base, rig.ear_r.fold),
            ear_r_tip: v4(rig.ear_r.tip, rig.tongue_out),
            leg_fl_root: v4(rig.leg_fl.root, 0.0),
            leg_fl_mid: v4(rig.leg_fl.mid, 0.0),
            leg_fl_foot: v4(rig.leg_fl.foot, rig.leg_fl.paw_spread),
            leg_fr_root: v4(rig.leg_fr.root, 0.0),
            leg_fr_mid: v4(rig.leg_fr.mid, 0.0),
            leg_fr_foot: v4(rig.leg_fr.foot, rig.leg_fr.paw_spread),
            leg_bl_root: v4(rig.leg_bl.root, 0.0),
            leg_bl_mid: v4(rig.leg_bl.mid, 0.0),
            leg_bl_foot: v4(rig.leg_bl.foot, rig.leg_bl.paw_spread),
            leg_br_root: v4(rig.leg_br.root, 0.0),
            leg_br_mid: v4(rig.leg_br.mid, 0.0),
            leg_br_foot: v4(rig.leg_br.foot, rig.leg_br.paw_spread),
            bound_center_r: v4(rig.bound_center, rig.bound_radius),
            eye_params: [
                rig.eye_look.x,
                rig.eye_look.y,
                rig.shadow_alpha,
                rig.shadow_scale.max(0.35),
            ],
            view_params: [width as f32, height as f32, center.x, center.y],
            render_params: [scale.max(0.25), 3.65, time_secs, (TAIL_COUNT - 1) as f32],
            acc_params: [
                rig.accessory.id() as f32,
                rig.mouth_fish.clamp(0.0, 1.0),
                rig.eye_dizzy.clamp(0.0, 1.0),
                rig.rain_umbrella.clamp(0.0, 1.0),
            ],
            fx_params: [
                rig.liquid_melt.clamp(0.0, 1.0),
                rig.night_warmth.clamp(0.0, 1.0),
                rig.portal_open.clamp(0.0, 1.15),
                rig.cat_sink.max(0.0),
            ],
            extra_fx: extra_fx.to_vec4(),
        }
    }
}
