// =============================================================================
// CatCursor 2.0 Unified 3D SDF Raymarching Shader (WGSL)
// 1:1 visual sculpt & matte flock/blind-box shading aligned with v1.0:
// - 2x2 SSAA fullscreen triangle (zero vertex buffer)
// - 7-segment flexible spine (v1-tight radii & smin 4.2..4.6)
// - 14-segment tapered damped spring tail (smin 1.1, pelvis join 2.8)
// - 4 two-bone IK limbs (v1 proportions, clean paws unless spreading)
// - v1 golden ellipsoid head + delicate muzzle puffs & tiny chin (zero bulbous cheeks)
// - v1 rounded triangle ears with inner concavity shading
// - NO 3D rod whiskers (zero spiky white wires / aliased sticker outline)
// - All 7 v1 3D SDF accessories + 3D pink tongue + 3D roasted mini dried fish
// - 100% matte fur (spec_str = 0.0) + smooth directional plush grain + 2-tap AO
// - Dual-starlight surface-projected eyes with dynamic boba pupil dilation
// - 3.65px pure white die-cut sticker outline + soft ground contact shadow
// - STRICT premultiplied alpha output: vec4<f32>(rgb * a, a)
// =============================================================================

struct CatUniforms {
    spine: array<vec4<f32>, 7>,
    tail: array<vec4<f32>, 14>,

    head_pos_s: vec4<f32>,
    head_right: vec4<f32>,
    head_up: vec4<f32>,
    head_fwd: vec4<f32>,

    body_right: vec4<f32>,
    body_up: vec4<f32>,
    body_fwd: vec4<f32>,

    ear_l_base: vec4<f32>,
    ear_l_tip: vec4<f32>,
    ear_r_base: vec4<f32>,
    ear_r_tip: vec4<f32>,

    leg_fl_root: vec4<f32>,
    leg_fl_mid: vec4<f32>,
    leg_fl_foot: vec4<f32>,

    leg_fr_root: vec4<f32>,
    leg_fr_mid: vec4<f32>,
    leg_fr_foot: vec4<f32>,

    leg_bl_root: vec4<f32>,
    leg_bl_mid: vec4<f32>,
    leg_bl_foot: vec4<f32>,

    leg_br_root: vec4<f32>,
    leg_br_mid: vec4<f32>,
    leg_br_foot: vec4<f32>,

    bound_center_r: vec4<f32>,
    eye_params: vec4<f32>,
    view_params: vec4<f32>,
    render_params: vec4<f32>,
    acc_params: vec4<f32>,
    fx_params: vec4<f32>,
    extra_fx: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: CatUniforms;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var out: VsOut;
    let x = f32((vid << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(vid & 2u) * 2.0 - 1.0;
    out.pos = vec4<f32>(x, y, 0.0, 1.0);
    return out;
}

const CAMERA_ELEV_RAD: f32 = 0.41887902; // 24 deg
const MAT_BODY: i32 = 0;
const MAT_HEAD: i32 = 1;
const MAT_EAR: i32 = 2;
const MAT_LIMB: i32 = 3;
const MAT_TAIL: i32 = 4;
const MAT_COLLAR: i32 = 5;
const MAT_BELL: i32 = 6;
const MAT_SCARF: i32 = 7;
const MAT_SUNGLASSES: i32 = 8;
const MAT_ORANGE: i32 = 9;
const MAT_STEM: i32 = 10;
const MAT_LEAF: i32 = 11;
const MAT_GOLD: i32 = 12;
const MAT_GEM: i32 = 13;
const MAT_HEADPHONE: i32 = 14;
const MAT_BOW: i32 = 15;
const MAT_TONGUE: i32 = 16;
const MAT_FISH: i32 = 17;
const MAT_UMBRELLA_TOP: i32 = 18;
const MAT_UMBRELLA_WOOD: i32 = 19;
const MAT_GLASSES_FRAME: i32 = 20;
const MAT_BERET: i32 = 21;
const MAT_BERET_TRIM: i32 = 22;
const MAT_STRAWBERRY: i32 = 23;

fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = clamp(0.5 + 0.5 * (b - a) / k, 0.0, 1.0);
    return mix(b, a, h) - k * h * (1.0 - h);
}

fn sd_sphere(p: vec3<f32>, c: vec3<f32>, r: f32) -> f32 {
    return length(p - c) - r;
}

fn sd_round_cone(p: vec3<f32>, a: vec3<f32>, b: vec3<f32>, r1: f32, r2: f32) -> f32 {
    let ba = b - a;
    let l2 = dot(ba, ba);
    if l2 < 1e-5 {
        return length(p - a) - max(r1, r2);
    }
    let pa = p - a;
    let h = clamp(dot(pa, ba) / l2, 0.0, 1.0);
    return length(pa - ba * h) - mix(r1, r2, h);
}

fn sd_ellipsoid_local(q: vec3<f32>, r: vec3<f32>) -> f32 {
    let k0 = length(q / r);
    if k0 < 1e-5 {
        return -min(r.x, min(r.y, r.z));
    }
    let k1 = length(q / (r * r));
    return k0 * (k0 - 1.0) / max(k1, 1e-5);
}

fn limb_sdf(
    p: vec3<f32>,
    root: vec3<f32>,
    mid: vec3<f32>,
    foot: vec3<f32>,
    spread: f32,
    r_top: f32,
    r_mid: f32,
    r_paw: f32,
) -> f32 {
    var d = min(
        sd_round_cone(p, root, mid, r_top, r_mid),
        sd_round_cone(p, mid, foot, r_mid, r_paw),
    );
    // Only expand delicate biscuit-making paw cushion when actively spreading toes!
    if spread > 0.05 {
        let s = (spread - 0.05) / 0.95;
        let pad_r = vec3<f32>(r_paw * (1.0 + s * 0.22), r_paw * 0.88, r_paw * (1.0 + s * 0.26));
        let pad = sd_ellipsoid_local(p - (foot + vec3<f32>(0.0, -0.25, 0.0)), pad_r);
        d = smin(d, pad, 1.4);
    }
    return d;
}

fn head_local(p: vec3<f32>) -> vec3<f32> {
    let inv_hs = 1.0 / max(u.head_pos_s.w, 0.25);
    let d = (p - u.head_pos_s.xyz) * inv_hs;
    return vec3<f32>(dot(d, u.head_right.xyz), dot(d, u.head_up.xyz), dot(d, u.head_fwd.xyz));
}

fn body_local(p: vec3<f32>) -> vec3<f32> {
    // v1 Mid reference = spine[2] (sits cleanly between Pelvis=spine[0] and Chest=spine[4])
    let d = p - u.spine[2].xyz;
    return vec3<f32>(dot(d, u.body_right.xyz), dot(d, u.body_up.xyz), dot(d, u.body_fwd.xyz));
}

// Single unified SDF query (called from EXACTLY ONE call site inside eval_sample so FXC
// emits only 1 copy of the geometry IR instead of 4 inlined copies!).
fn eval_scene(p: vec3<f32>, need_mat: bool) -> vec2<f32> {
    let skin = i32(u.head_right.w + 0.5);
    let is_slender = skin == 0;
    let ts = select(1.12, 0.89, is_slender);
    let ls = select(1.06, 0.92, is_slender);

    // 1. 7-segment flexible spine (tight waist & smin so belly never swallows legs)
    var d_body = sd_round_cone(p, u.spine[0].xyz, u.spine[1].xyz, u.spine[0].w, u.spine[1].w);
    d_body = smin(d_body, sd_round_cone(p, u.spine[1].xyz, u.spine[2].xyz, u.spine[1].w, u.spine[2].w), 3.0);
    d_body = smin(d_body, sd_round_cone(p, u.spine[2].xyz, u.spine[3].xyz, u.spine[2].w, u.spine[3].w), 2.8);
    d_body = smin(d_body, sd_round_cone(p, u.spine[3].xyz, u.spine[4].xyz, u.spine[3].w, u.spine[4].w), 3.0);
    d_body = smin(d_body, sd_round_cone(p, u.spine[4].xyz, u.spine[5].xyz, u.spine[4].w, u.spine[5].w), 3.0);
    d_body = smin(d_body, sd_round_cone(p, u.spine[5].xyz, u.spine[6].xyz, u.spine[5].w, u.spine[6].w), 2.8);

    // 1b. 1:1 v1 3D liquid mochi puddle melt (top-edge window squeeze)
    let liq = clamp(u.fx_params.x, 0.0, 1.0);
    if liq > 0.01 {
        let puddle_c = vec3<f32>(
            (u.spine[0].x + u.spine[4].x) * 0.5,
            4.6 + (1.0 - liq) * 3.4,
            (u.spine[0].z + u.spine[4].z) * 0.5,
        );
        let dp = p - puddle_c;
        let dp_y = select(dp.y, dp.y * 1.55, dp.y < 0.0);
        let puddle_r = vec3<f32>(14.5 + liq * 20.0, 9.8 - liq * 3.8, 16.5 + liq * 15.5) * ts;
        let d_puddle = sd_ellipsoid_local(vec3<f32>(dp.x, dp_y, dp.z), puddle_r);
        d_body = smin(d_body, d_puddle, 5.5 + liq * 7.5);
    }

    // 2. 1:1 v1 golden ellipsoid head + delicate muzzle puffs & tiny rounded chin (NO bulbous cheek spheres!)
    let hl = head_local(p);
    let hsq = clamp(u.head_up.w, 0.0, 1.0);
    let cheek = smoothstep(4.0, -10.0, hl.y) * select(3.1, 2.0, is_slender);
    var head_rad = select(
        vec3<f32>(22.4 + cheek, 18.1, 19.0),
        vec3<f32>(20.4 + cheek, 17.2, 19.0),
        is_slender,
    );
    head_rad *= vec3<f32>(1.0 + hsq * 0.08, 1.0 - hsq * 0.14, 1.0 + hsq * 0.04);
    var d_head = sd_ellipsoid_local(hl + vec3<f32>(0.0, hsq * 2.2, 0.0), head_rad);

    let hl_sq = vec3<f32>(abs(hl.x), hl.y + hsq * 2.0, hl.z);
    let d_muzzle = sd_ellipsoid_local(hl_sq - vec3<f32>(3.4, -4.6, 16.4), vec3<f32>(4.3, 3.3, 4.1));
    let d_chin = sd_ellipsoid_local(vec3<f32>(hl.x, hl.y + hsq * 2.0 + 8.4, hl.z - 14.5), vec3<f32>(4.5, 2.8, 3.6));
    d_head = smin(d_head, min(d_muzzle, d_chin), 2.3);

    // 3. 1:1 v1 rounded triangle ears (no bull horns!)
    let ear_r0 = select(8.4, 8.0, is_slender);
    let ear_r1 = select(2.2, 1.9, is_slender);
    let d_ear = min(
        sd_round_cone(p, u.ear_l_base.xyz, u.ear_l_tip.xyz, ear_r0, ear_r1),
        sd_round_cone(p, u.ear_r_base.xyz, u.ear_r_tip.xyz, ear_r0, ear_r1),
    );
    var d = smin(d_body, smin(d_head, d_ear, 3.0), 4.8 + liq * 3.4);

    // 4. 4 two-bone IK plush chibi short limbs (rounded plump paws, zero pointy elbows/knees)
    let d_fl = limb_sdf(p, u.leg_fl_root.xyz, u.leg_fl_mid.xyz, u.leg_fl_foot.xyz, u.leg_fl_foot.w, 5.0 * ls, 4.4 * ls, 4.4 * ls);
    let d_fr = limb_sdf(p, u.leg_fr_root.xyz, u.leg_fr_mid.xyz, u.leg_fr_foot.xyz, u.leg_fr_foot.w, 5.0 * ls, 4.4 * ls, 4.4 * ls);
    let d_bl = limb_sdf(p, u.leg_bl_root.xyz, u.leg_bl_mid.xyz, u.leg_bl_foot.xyz, u.leg_bl_foot.w, 5.5 * ls, 4.6 * ls, 4.4 * ls);
    let d_br = limb_sdf(p, u.leg_br_root.xyz, u.leg_br_mid.xyz, u.leg_br_foot.xyz, u.leg_br_foot.w, 5.5 * ls, 4.6 * ls, 4.4 * ls);
    let d_limb = min(min(d_fl, d_fr), min(d_bl, d_br));
    d = smin(d, d_limb, 2.3 + liq * 4.5);

    // 5. 14-segment plush short single-arc tail (runtime bound prevents FXC unroll bloat)
    let n_tail = clamp(i32(u.render_params.w), 0, 13);
    var d_tail = 1e6;
    for (var i = 0; i < n_tail; i = i + 1) {
        let seg_d = sd_round_cone(p, u.tail[i].xyz, u.tail[i + 1].xyz, u.tail[i].w, u.tail[i + 1].w);
        if i == 0 {
            d_tail = seg_d;
        } else {
            d_tail = smin(d_tail, seg_d, 1.3);
        }
    }
    d = smin(d, d_tail, 3.4);

    // 6. All 7 v1 3D SDF Accessories (short-circuited when acc == 0)
    let acc = i32(u.acc_params.x + 0.5);
    var d_acc = 1e5;
    var acc_mat = MAT_BODY;
    if acc > 0 {
        let collar_c = u.spine[6].xyz * 0.48 + u.spine[4].xyz * 0.52;
        let np = p - collar_c;
        let nl = vec3<f32>(dot(np, u.body_right.xyz), dot(np, u.body_up.xyz), dot(np, u.body_fwd.xyz));
        let cy = nl.y * 0.96 - nl.z * 0.28;
        let cz = nl.y * 0.28 + nl.z * 0.96;

        if acc == 1 {
            // BellCollar (radius nudged to 12.6*ts so collar band shows cleanly on SmokyTabby)
            let d_collar = length(vec2<f32>(length(vec2<f32>(nl.x, cz)) - 12.6 * ts, cy)) - 2.55;
            let bell_c = collar_c + u.body_fwd.xyz * (14.1 * ts) - u.body_up.xyz * 4.2;
            let d_bell = sd_sphere(p, bell_c, 4.1);
            if d_bell < d_collar {
                d_acc = d_bell;
                acc_mat = MAT_BELL;
            } else {
                d_acc = d_collar;
                acc_mat = MAT_COLLAR;
            }
        } else if acc == 2 {
            // Scarf
            let rib = sin(atan2(cz, nl.x) * 14.0) * 0.24;
            let d_wrap = length(vec2<f32>(length(vec2<f32>(nl.x, cz)) - 12.6 * ts, cy)) - (3.85 + rib);
            let st0 = collar_c + u.body_fwd.xyz * (12.0 * ts) + u.body_right.xyz * (4.2 * ts) - u.body_up.xyz * 1.5;
            let st1 = collar_c + u.body_fwd.xyz * (14.4 * ts) + u.body_right.xyz * (7.8 * ts) - u.body_up.xyz * 14.0;
            d_acc = smin(d_wrap, sd_round_cone(p, st0, st1, 3.6, 2.9), 1.5);
            acc_mat = MAT_SCARF;
        } else if acc == 3 {
            // Sunglasses
            let hl_s = vec3<f32>(hl.x, hl.y + hsq * 1.6, hl.z);
            let d_lens_l = sd_ellipsoid_local(hl_s - vec3<f32>(7.8, 0.8, 19.3), vec3<f32>(6.9, 5.5, 2.7));
            let d_lens_r = sd_ellipsoid_local(hl_s - vec3<f32>(-7.8, 0.8, 19.3), vec3<f32>(6.9, 5.5, 2.7));
            let d_bridge = sd_round_cone(hl_s, vec3<f32>(-2.6, 2.3, 20.5), vec3<f32>(2.6, 2.3, 20.5), 1.05, 1.05);
            let d_arm_l = sd_round_cone(hl_s, vec3<f32>(13.8, 2.2, 17.6), vec3<f32>(18.8, 3.2, 4.0), 0.95, 0.85);
            let d_arm_r = sd_round_cone(hl_s, vec3<f32>(-13.8, 2.2, 17.6), vec3<f32>(-18.8, 3.2, 4.0), 0.95, 0.85);
            d_acc = min(min(d_lens_l, d_lens_r), min(d_bridge, min(d_arm_l, d_arm_r)));
            acc_mat = MAT_SUNGLASSES;
        } else if acc == 4 {
            // PinkBow
            let d_rib = length(vec2<f32>(length(vec2<f32>(nl.x, cz)) - 12.6 * ts, cy)) - 2.10;
            let bow_c = collar_c + u.body_fwd.xyz * (14.2 * ts) - u.body_up.xyz * 2.5;
            let d_lobe_l = sd_round_cone(p, bow_c, bow_c + u.body_right.xyz * 8.4 + u.body_up.xyz * 1.4 - u.body_fwd.xyz * 1.0, 2.0, 4.4);
            let d_lobe_r = sd_round_cone(p, bow_c, bow_c - u.body_right.xyz * 8.4 + u.body_up.xyz * 1.4 - u.body_fwd.xyz * 1.0, 2.0, 4.4);
            let d_knot = sd_sphere(p, bow_c + u.body_fwd.xyz * 1.1, 3.0);
            d_acc = min(d_rib, min(d_knot, min(d_lobe_l, d_lobe_r)));
            acc_mat = MAT_BOW;
        } else if acc == 5 {
            // Tangerine
            let hy_s = hl.y + hsq * 2.0;
            let d_orange = sd_ellipsoid_local(vec3<f32>(hl.x, hy_s - 19.2, hl.z - 1.2), vec3<f32>(7.6, 5.9, 7.6));
            let hl_v = vec3<f32>(hl.x, hy_s, hl.z);
            let d_stem = sd_round_cone(hl_v, vec3<f32>(0.0, 24.4, 1.2), vec3<f32>(0.4, 27.6, 1.4), 1.05, 0.85);
            let lpx = hl.x - 3.6;
            let lpy = hy_s - 26.8;
            let rx = lpx * 0.887 + lpy * 0.462;
            let ry = -lpx * 0.462 + lpy * 0.887;
            let d_leaf = sd_ellipsoid_local(vec3<f32>(rx, ry, hl.z - 1.3), vec3<f32>(4.1, 0.95, 2.15));
            d_acc = d_orange;
            acc_mat = MAT_ORANGE;
            if d_stem < d_acc {
                d_acc = d_stem;
                acc_mat = MAT_STEM;
            }
            if d_leaf < d_acc {
                d_acc = d_leaf;
                acc_mat = MAT_LEAF;
            }
        } else if acc == 6 {
            // Crown
            let hy_s = hl.y + hsq * 2.0;
            let qx = hl.x - 2.4;
            let qy = hy_s - 18.2;
            let kv = vec3<f32>(qx * 0.987 + qy * 0.159, -qx * 0.159 + qy * 0.987, hl.z - 1.8);
            let d_band = length(vec2<f32>(length(kv.xz) - 8.2, kv.y * 0.78)) - 1.85;
            var d_sp = min(sd_round_cone(kv, vec3<f32>(0.0, 1.4, 8.2), vec3<f32>(0.0, 7.6, 9.4), 2.35, 0.85), sd_sphere(kv, vec3<f32>(0.0, 7.6, 9.4), 1.15));
            d_sp = min(d_sp, min(sd_round_cone(kv, vec3<f32>(7.799, 1.4, 2.534), vec3<f32>(8.940, 7.6, 2.905), 2.35, 0.85), sd_sphere(kv, vec3<f32>(8.940, 7.6, 2.905), 1.15)));
            d_sp = min(d_sp, min(sd_round_cone(kv, vec3<f32>(4.820, 1.4, -6.634), vec3<f32>(5.525, 7.6, -7.605), 2.35, 0.85), sd_sphere(kv, vec3<f32>(5.525, 7.6, -7.605), 1.15)));
            d_sp = min(d_sp, min(sd_round_cone(kv, vec3<f32>(-4.820, 1.4, -6.634), vec3<f32>(-5.525, 7.6, -7.605), 2.35, 0.85), sd_sphere(kv, vec3<f32>(-5.525, 7.6, -7.605), 1.15)));
            d_sp = min(d_sp, min(sd_round_cone(kv, vec3<f32>(-7.799, 1.4, 2.534), vec3<f32>(-8.940, 7.6, 2.905), 2.35, 0.85), sd_sphere(kv, vec3<f32>(-8.940, 7.6, 2.905), 1.15)));
            let d_gold = min(d_band, d_sp);
            let d_gem = sd_sphere(kv, vec3<f32>(0.0, 0.9, 10.1), 1.85);
            if d_gem < d_gold {
                d_acc = d_gem;
                acc_mat = MAT_GEM;
            } else {
                d_acc = d_gold;
                acc_mat = MAT_GOLD;
            }
        } else if acc == 7 {
            // Headphones
            let hy_s = hl.y + hsq * 2.0;
            let br = length(vec2<f32>(hl.x / 22.8, (hy_s - 1.0) / 20.6));
            var d_arc = length(vec2<f32>((br - 1.0) * 21.0, (hl.z + 0.5) * 0.72)) - 2.35;
            d_arc = max(d_arc, 0.2 - hy_s);
            let abs_x = abs(hl.x);
            let ecy = hy_s + 0.2;
            let ecz = hl.z + 0.5;
            let d_cup = sd_ellipsoid_local(vec3<f32>(abs_x - 21.8, ecy, ecz), vec3<f32>(4.6, 7.6, 7.6));
            let r_cup = length(vec2<f32>(ecy, ecz)) - 4.7;
            let d_ring = length(vec2<f32>(r_cup, abs_x - 25.3)) - 1.15;
            let d_hp = min(d_arc, d_cup);
            if d_ring < d_hp {
                d_acc = d_ring;
                acc_mat = MAT_ORANGE;
            } else {
                d_acc = d_hp;
                acc_mat = MAT_HEADPHONE;
            }
        } else if acc == 8 {
            // DeskMew 2.0: Round thin black-frame scholar glasses (hollow rings never occlude eyes!)
            let hy_s = hl.y + hsq * 1.6;
            let ex = select(8.6, 8.1, is_slender);
            let ey = 0.85;
            let ez = 19.6;
            let r_ring = 6.25;
            let abs_x = abs(hl.x);
            let dx = abs_x - ex;
            let dy = hy_s - ey;
            // Gently wrap lens plane back around outer cheeks for crisp 3/4 side fit
            let z_wrap = ez - max(0.0, abs_x - (ex - 1.5)) * 0.16;
            let d_ring = length(vec2<f32>(length(vec2<f32>(dx, dy)) - r_ring, hl.z - z_wrap)) - 1.12;
            // Delicate arched nose bridge connecting inner rims
            let b_span = max(1.6, ex - r_ring + 0.35);
            let b_arch = cos(clamp(hl.x / b_span, -1.0, 1.0) * 1.570796) * 0.85;
            let d_bridge = sd_round_cone(
                vec3<f32>(hl.x, hy_s - b_arch, hl.z),
                vec3<f32>(-b_span, ey + 1.05, ez + 0.35),
                vec3<f32>(b_span, ey + 1.05, ez + 0.35),
                0.92,
                0.92,
            );
            // Slender curved temple arms hugging both Siamese and SmokyTabby cheeks (constant endpoints -> 1-Lipschitz!)
            let arm_out_x = select(21.4, 19.6, is_slender);
            let arm_start_x = ex + r_ring - 0.4;
            let z_arm_start = ez - max(0.0, arm_start_x - (ex - 1.5)) * 0.16 - 0.8;
            let d_arm = sd_round_cone(
                vec3<f32>(abs_x, hy_s, hl.z),
                vec3<f32>(arm_start_x, ey + 1.35, z_arm_start),
                vec3<f32>(arm_out_x, ey + 2.6, 3.2),
                0.92,
                0.82,
            );
            d_acc = min(min(d_ring, d_bridge), d_arm);
            acc_mat = MAT_GLASSES_FRAME;
        } else if acc == 9 {
            // DeskMew 2.0: Cozy tilted warm caramel-oatmeal painter beret (clears both ears cleanly!)
            let hy_s = hl.y + hsq * 2.0;
            let bx = hl.x - 1.8;
            let by = hy_s - select(18.6, 17.8, is_slender);
            let bz = hl.z + 1.4;
            // Tilt playfully toward left ear while staying nestled cleanly between the ear bases
            let ct = 0.9689; // cos(0.25)
            let st = 0.2474; // sin(0.25)
            let qx = bx * ct + by * st;
            let qy = -bx * st + by * ct;
            let qz = bz;
            let b_ang = atan2(qz, qx);
            let soft_pleat = sin(b_ang * 5.0 + 0.6) * 0.35;
            // Soft tucked headband rim + plump rounded wool crown
            let d_band = length(vec2<f32>(length(vec2<f32>(qx, qz)) - 9.4, qy + 1.8)) - 1.65;
            let crown_r = vec3<f32>(13.6 + soft_pleat, 4.7, 13.0 + soft_pleat);
            let d_crown_raw = sd_ellipsoid_local(vec3<f32>(qx, qy - 2.3, qz), crown_r);
            let d_crown = smin(d_crown_raw, d_band, 2.2);
            // Cute tiny curved stem finial at the very top
            let d_stem = sd_round_cone(
                vec3<f32>(qx, qy, qz),
                vec3<f32>(0.0, 6.4, 0.0),
                vec3<f32>(1.2, 9.6, -0.5),
                1.05,
                0.85,
            );
            if d_stem < d_crown || (d_band < d_crown_raw - 0.35 && qy < -0.5) {
                d_acc = min(d_stem, d_crown);
                acc_mat = MAT_BERET_TRIM;
            } else {
                d_acc = d_crown;
                acc_mat = MAT_BERET;
            }
        } else if acc == 10 {
            // DeskMew 2.0: Sweet red strawberry hairclip pinned neatly in front of left ear (+X side)
            let hy_s = hl.y + hsq * 2.0;
            let sx = hl.x - select(12.2, 11.1, is_slender);
            let sy = hy_s - select(12.2, 11.6, is_slender);
            let sz = hl.z - 9.8;
            // Align flush along upper-left forehead curvature
            let c1 = 0.8192; // cos(35 deg)
            let s1 = 0.5736; // sin(35 deg)
            let u1x = sx * c1 + sy * s1;
            let u1y = -sx * s1 + sy * c1;
            let c2 = 0.8660; // cos(30 deg)
            let s2 = 0.5000; // sin(30 deg)
            let q = vec3<f32>(u1x * c2 - sz * s2, u1y, u1x * s2 + sz * c2);
            // Plump tapered strawberry berry + 3 tiny calyx leaves + subtle gold clip bar
            let d_berry = sd_round_cone(q, vec3<f32>(0.0, 0.8, 1.4), vec3<f32>(0.0, -3.0, 1.5), 3.35, 1.75);
            let d_l1 = sd_ellipsoid_local(q - vec3<f32>(0.0, 3.6, 1.5), vec3<f32>(1.5, 1.15, 1.25));
            let d_l2 = sd_ellipsoid_local(q - vec3<f32>(2.2, 3.0, 1.35), vec3<f32>(1.7, 0.95, 1.15));
            let d_l3 = sd_ellipsoid_local(q - vec3<f32>(-2.2, 3.0, 1.35), vec3<f32>(1.7, 0.95, 1.15));
            let d_leaves = min(d_l1, min(d_l2, d_l3));
            let d_clip = sd_round_cone(q, vec3<f32>(-4.2, -0.4, 0.2), vec3<f32>(4.2, -0.4, 0.2), 0.95, 0.95);
            d_acc = d_berry;
            acc_mat = MAT_STRAWBERRY;
            if d_leaves < d_acc {
                d_acc = d_leaves;
                acc_mat = MAT_LEAF;
            }
            if d_clip < d_acc {
                d_acc = d_clip;
                acc_mat = MAT_GOLD;
            }
        }
    }

    // 7. Cute 3D pink tongue (FaceGrooming paw licks)
    let t_out = clamp(u.ear_r_tip.w, 0.0, 1.0);
    if t_out > 0.05 {
        let tx = hl.x;
        let ty = (hl.y + hsq * 2.0) + 6.9 + t_out * 1.8;
        let tz = hl.z - (17.2 + t_out * 2.8);
        let d_tongue = sd_ellipsoid_local(
            vec3<f32>(tx, ty * 0.92 + tz * 0.39, -ty * 0.39 + tz * 0.92),
            vec3<f32>(2.3 + t_out * 0.8, 1.15, 2.0 + t_out * 2.2),
        );
        if d_tongue < d_acc {
            d_acc = d_tongue;
            acc_mat = MAT_TONGUE;
        }
    }

    // 8. True 3D SDF roasted mini dried fish held in mouth seam
    let m_fish = clamp(u.acc_params.y, 0.0, 1.0);
    if m_fish > 0.04 {
        let fs = 0.25 + 0.75 * m_fish;
        let fx0 = hl.x;
        let fy0 = (hl.y + hsq * 2.0) + 7.3;
        let fz = hl.z - 20.2;
        let fx = fx0 * 0.9903 + fy0 * 0.1392;
        let fy = -fx0 * 0.1392 + fy0 * 0.9903;
        let d_fish_body = sd_ellipsoid_local(vec3<f32>(fx - 0.8 * fs, fy, fz), vec3<f32>(7.4 * fs, 2.85 * fs, 2.45 * fs));
        let d_fish_dorsal = sd_ellipsoid_local(vec3<f32>(fx - 0.4 * fs, fy - 2.45 * fs, fz), vec3<f32>(2.5 * fs, 1.25 * fs, 1.1 * fs));
        var d_fish = smin(d_fish_body, d_fish_dorsal, 0.9 * fs);
        if fx < -2.2 * fs {
            let tx = fx + 7.2 * fs;
            let ty_u = fy - 1.75 * fs;
            let ty_l = fy + 1.75 * fs;
            let d_tail_u = sd_ellipsoid_local(vec3<f32>(tx * 0.8480 - ty_u * 0.5299, tx * 0.5299 + ty_u * 0.8480, fz), vec3<f32>(3.6 * fs, 1.45 * fs, 1.15 * fs));
            let d_tail_l = sd_ellipsoid_local(vec3<f32>(tx * 0.8480 + ty_l * 0.5299, -tx * 0.5299 + ty_l * 0.8480, fz), vec3<f32>(3.6 * fs, 1.45 * fs, 1.15 * fs));
            d_fish = smin(d_fish, min(d_tail_u, d_tail_l), 1.0 * fs);
        }
        if d_fish < d_acc {
            d_acc = d_fish;
            acc_mat = MAT_FISH;
        }
    }

    // 9. Stage C cozy mini 3D rain umbrella (u.acc_params.w in 0..1)
    let umb = clamp(u.acc_params.w, 0.0, 1.0);
    if umb > 0.05 {
        let us = smoothstep(0.05, 0.92, umb);
        let hs_u = u.head_pos_s.w;
        // Anchor gently above head in world space with a slight playful tilt
        let pivot = u.head_pos_s.xyz + vec3<f32>(3.0 * us, (25.0 + 9.0 * us) * hs_u, -1.5);
        let tilt = 0.16;
        let ct = cos(tilt);
        let st = sin(tilt);
        let q0 = p - pivot;
        let qu = vec3<f32>(q0.x * ct + q0.y * st, -q0.x * st + q0.y * ct, q0.z);
        let r_can = 31.0 * us;
        let h_can = 16.5 * us;
        // Soft dome shell cut off cleanly along the rim with scalloped gentle wave
        let dome_outer = sd_ellipsoid_local(qu, vec3<f32>(r_can, h_can, r_can));
        let dome_inner = sd_ellipsoid_local(qu + vec3<f32>(0.0, 1.8 * us, 0.0), vec3<f32>(r_can * 0.93, h_can * 0.88, r_can * 0.93));
        let scallop = sin(atan2(qu.z, qu.x) * 8.0) * 1.15 * us;
        let d_canopy = max(max(dome_outer, -dome_inner), (-qu.y) - (1.0 * us + scallop));
        // Cute top wooden knob finial + rounded handle shaft down alongside the cheek
        let d_knob = sd_round_cone(qu, vec3<f32>(0.0, h_can - 0.6 * us, 0.0), vec3<f32>(0.0, h_can + 4.4 * us, 0.0), 1.7 * us, 1.2 * us);
        let d_shaft = sd_round_cone(qu, vec3<f32>(0.0, h_can - 0.5 * us, 0.0), vec3<f32>(0.0, -25.0 * hs_u * us, 0.0), 1.15 * us, 1.15 * us);
        let hook_c = qu - vec3<f32>(3.0 * us, -25.0 * hs_u * us, 0.0);
        let d_hook_raw = length(vec2<f32>(length(hook_c.xy) - 3.0 * us, hook_c.z)) - 1.15 * us;
        let d_hook = max(d_hook_raw, hook_c.y);
        let d_wood = min(d_knob, min(d_shaft, d_hook));
        let d_umb = min(d_canopy, d_wood);
        if d_umb < d_acc {
            d_acc = d_umb;
            acc_mat = select(MAT_UMBRELLA_WOOD, MAT_UMBRELLA_TOP, d_canopy <= d_wood);
        }
    }

    if d_acc < d {
        return vec2<f32>(d_acc, f32(acc_mat));
    }

    var mat = MAT_BODY;
    if need_mat && d < 0.16 {
        if d_ear < d_head - 0.5 && d_ear <= d + 1.2 {
            mat = MAT_EAR;
        } else if d_head <= d_body + 1.0 && d_head <= d_limb && d_head <= d_tail {
            mat = MAT_HEAD;
        } else if d_tail <= d_body && d_tail <= d_limb {
            mat = MAT_TAIL;
        } else {
            let paw_r = select(5.2, 6.4, is_slender);
            let d_paw = min(
                min(sd_sphere(p, u.leg_fl_foot.xyz, paw_r), sd_sphere(p, u.leg_fr_foot.xyz, paw_r)),
                min(sd_sphere(p, u.leg_bl_foot.xyz, paw_r), sd_sphere(p, u.leg_br_foot.xyz, paw_r)),
            );
            mat = select(MAT_BODY, MAT_LIMB, d_paw <= d + 1.8);
        }
    }
    return vec2<f32>(d, f32(mat));
}

fn eval_sample(px: f32, py: f32) -> vec4<f32> {
    let scale = u.render_params.x;
    let outline_world = u.render_params.y;
    let aa_world = clamp(0.85 / scale, 0.45, 1.85);
    let outline_limit = outline_world + aa_world + 1.4;

    let sin_e = sin(CAMERA_ELEV_RAD);
    let cos_e = cos(CAMERA_ELEV_RAD);

    // Optional gentle paper-flutter micro-sway while floating (zero overhead when extra_fx.w <= 0.02)
    let flutter = clamp(u.extra_fx.w, 0.0, 1.0);
    var sample_px = px;
    var sample_py = py;
    if flutter > 0.02 {
        let t_fl = u.render_params.z;
        let rel = vec2<f32>(px - u.view_params.z, py - u.view_params.w);
        let ang = sin(t_fl * 6.4) * 0.14 * flutter;
        let ca = cos(ang);
        let sa = sin(ang);
        let sway_x = sin(t_fl * 3.8) * 3.5 * scale * flutter;
        let rot = vec2<f32>(rel.x * ca - rel.y * sa, rel.x * sa + rel.y * ca);
        sample_px = u.view_params.z + rot.x + sway_x;
        sample_py = u.view_params.w + rot.y;
    }

    // Stage B spatial cat portal (indigo night ellipse + warm golden front rim + clean sink clip)
    let portal_open = clamp(u.fx_params.z, 0.0, 1.15);
    let cat_sink = max(0.0, u.fx_params.w);
    let portal_cx = u.view_params.z;
    let portal_cy = u.view_params.w - 4.0 * scale;
    let p_rx = max(1.0, 34.0 * scale * portal_open);
    let p_ry = max(1.0, 12.0 * scale * portal_open);
    let pdx = (sample_px - portal_cx) / p_rx;
    let pdy = (sample_py - portal_cy) / p_ry;
    let pd2 = pdx * pdx + pdy * pdy;
    let below_portal_mouth = portal_open > 0.02 && cat_sink > 0.5 && sample_py > portal_cy && pd2 > 1.0;

    var portal_bg = vec4<f32>(0.0);
    var portal_rim = vec4<f32>(0.0);
    if portal_open > 0.02 {
        let pd = sqrt(max(0.0, pd2));
        if pd < 1.04 {
            let core_a = smoothstep(1.02, 0.90, pd) * clamp(portal_open, 0.0, 1.0) * 0.96;
            let swirl = clamp(pd, 0.0, 1.0);
            let void_col = mix(vec3<f32>(0.02, 0.03, 0.09), vec3<f32>(0.11, 0.13, 0.28), swirl * swirl);
            portal_bg = vec4<f32>(void_col * core_a, core_a);
        }
        // Soft golden lower lip arc (sits in front of the diving cat!)
        if sample_py >= portal_cy - 1.5 * scale && abs(pd - 1.0) < 0.20 {
            let rim_a = smoothstep(0.20, 0.04, abs(pd - 1.0)) * clamp(0.88 * portal_open, 0.0, 1.0);
            let rim_c = vec3<f32>(1.0, 0.94, 0.80);
            portal_rim = vec4<f32>(rim_c * rim_a, rim_a);
        }
    }

    if below_portal_mouth {
        // Cat pixels sunk below the portal front lip are cleanly hidden (only golden rim remains)
        return portal_rim;
    }

    let sx = (sample_px - u.view_params.z) / scale;
    let sy = (u.view_params.w - (sample_py - cat_sink)) / scale;

    let view_dir = vec3<f32>(0.0, sin_e, cos_e);
    let ray_dir = vec3<f32>(0.0, -sin_e, -cos_e);
    let right_dir = vec3<f32>(1.0, 0.0, 0.0);
    let up_dir = vec3<f32>(0.0, cos_e, -sin_e);
    let ray_origin = right_dir * sx + up_dir * sy + view_dir * 165.0;

    // Ground plane soft contact shadow at Y = 0 (v1 placement & exp falloff)
    let shadow_alpha = clamp(u.eye_params.z, 0.0, 1.0);
    let shadow_scale = u.eye_params.w;
    var sh_a = 0.0;
    if shadow_alpha > 0.01 && abs(ray_dir.y) > 0.001 {
        let t_gnd = ray_origin.y / sin_e;
        if t_gnd > 0.0 {
            let gz = ray_origin.z + ray_dir.z * t_gnd;
            let sh_cx = (u.spine[0].x + u.spine[4].x) * 0.5 + 3.5;
            let sh_cz = (u.spine[0].z + u.spine[4].z) * 0.5 - 2.0;
            let ds = vec2<f32>((ray_origin.x - sh_cx) / (27.0 * shadow_scale), (gz - sh_cz) / (23.0 * shadow_scale));
            let d2_sh = dot(ds, ds);
            if d2_sh < 1.85 {
                sh_a = exp(-d2_sh * 2.15) * shadow_alpha;
            }
        }
    }

    // Fast bounding sphere early rejection (expanded when mini 3D rain umbrella is open)
    let umb_pad = clamp(u.acc_params.w, 0.0, 1.0) * 42.0;
    let oc = u.bound_center_r.xyz - ray_origin;
    let t_ca = dot(oc, ray_dir);
    let d2 = dot(oc, oc) - t_ca * t_ca;
    let bound_r = u.bound_center_r.w + outline_limit + 4.0 + umb_pad;
    if d2 > bound_r * bound_r {
        if portal_open > 0.02 && (portal_bg.a > 0.002 || portal_rim.a > 0.002) {
            let c_rgb = portal_rim.rgb + portal_bg.rgb * (1.0 - portal_rim.a);
            let c_a = portal_rim.a + portal_bg.a * (1.0 - portal_rim.a);
            return vec4<f32>(c_rgb, c_a);
        }
        if sh_a > 0.002 {
            let sh_rgb = vec3<f32>(0.08, 0.09, 0.12);
            return vec4<f32>(sh_rgb * sh_a, sh_a);
        }
        return vec4<f32>(0.0);
    }

    let half_chord = sqrt(max(0.0, bound_r * bound_r - d2));
    var t = max(0.0, t_ca - half_chord);
    let t_max = t_ca + half_chord + 4.0;
    var min_dist = 1e6;
    var hit = false;
    var hit_mat = MAT_BODY;
    var hit_pos = ray_origin;

    // Unified single-call-site state machine loop:
    // - phase 0: raymarch (strictly capped at march_limit so every hit ALWAYS has 6 steps left for normal+AO!)
    // - phase 1..4: 4-tap tetrahedron surface normal (with zero-length guard)
    // - phase 5..6: 2-tap soft v1 AO (h = 2.8, h = 7.2)
    // FXC only compiles ONE copy of eval_scene instead of 4 inlined copies!
    let march_limit = min(i32(u.render_params.w) * 6, 72);
    let max_steps = march_limit + 6;
    var phase = 0;
    var norm_acc = vec3<f32>(0.0);
    var n = vec3<f32>(0.0, 1.0, 0.0);
    var ao1 = 1.0;
    var ao2 = 1.0;

    for (var step = 0; step < max_steps; step = step + 1) {
        var q = ray_origin + ray_dir * t;
        var norm_off = vec3<f32>(0.0);
        if phase >= 1 && phase <= 4 {
            let ni = phase - 1;
            let e = 0.22;
            norm_off = vec3<f32>(
                select(-e, e, (ni == 0) || (ni == 3)),
                select(-e, e, ni >= 2),
                select(-e, e, (ni == 1) || (ni == 3)),
            );
            q = hit_pos + norm_off;
        } else if phase == 5 {
            q = hit_pos + n * 2.8;
        } else if phase == 6 {
            q = hit_pos + n * 7.2;
        }

        let res = eval_scene(q, phase == 0);
        let dist = res.x;

        if phase == 0 {
            if dist < min_dist {
                min_dist = dist;
            }
            if dist < 0.10 {
                hit = true;
                hit_pos = q;
                hit_mat = i32(res.y + 0.5);
                phase = 1;
            } else if step + 1 >= march_limit {
                break;
            } else {
                t = t + max(dist * 0.86, 0.22);
                if t > t_max {
                    break;
                }
            }
        } else if phase <= 4 {
            norm_acc += norm_off * dist;
            if phase == 4 {
                let n_len = length(norm_acc);
                n = select(vec3<f32>(0.0, 1.0, 0.0), norm_acc / n_len, n_len > 1e-5);
            }
            phase = phase + 1;
        } else if phase == 5 {
            ao1 = clamp(dist / 2.8, 0.28, 1.0);
            phase = 6;
        } else {
            ao2 = clamp(dist / 7.2, 0.38, 1.0);
            break;
        }
    }

    if !hit {
        var bg = vec4<f32>(0.0);
        if min_dist < outline_limit {
            let border_a = smoothstep(outline_world + aa_world, outline_world - aa_world, min_dist);
            let halo_a = smoothstep(outline_limit, outline_world, min_dist) * 0.13;
            let bg_shadow_a = max(sh_a, halo_a);
            let total_a = border_a + bg_shadow_a * (1.0 - border_a);
            if total_a > 1e-4 {
                let rgb = (vec3<f32>(0.985, 0.985, 0.980) * border_a) / total_a;
                bg = vec4<f32>(rgb * total_a, total_a);
            }
        } else if sh_a > 0.002 {
            bg = vec4<f32>(vec3<f32>(0.08, 0.09, 0.12) * sh_a, sh_a);
        }
        if portal_open > 0.02 {
            // Layer: portal_bg -> cat/outline -> portal_rim
            let under_rgb = bg.rgb + portal_bg.rgb * (1.0 - bg.a);
            let under_a = bg.a + portal_bg.a * (1.0 - bg.a);
            let fin_rgb = portal_rim.rgb + under_rgb * (1.0 - portal_rim.a);
            let fin_a = portal_rim.a + under_a * (1.0 - portal_rim.a);
            return vec4<f32>(fin_rgb, fin_a);
        }
        return bg;
    }

    // === Surface shading (100% matte flock/blind-box fur, spec only on hard accessories/tongue!) ===
    let skin = i32(u.head_right.w + 0.5);
    let hl = head_local(hit_pos);
    let bl = body_local(hit_pos);
    let hsq = clamp(u.head_up.w, 0.0, 1.0);

    // 1:1 v1 smooth directional plush fur micro-grain (replaces noisy fur_hash!)
    var fur_grain = (sin(bl.x * 1.9 + sin(bl.z * 1.4) * 1.2) * cos(bl.y * 2.1 + bl.z * 0.8)) * 0.018;

    var col = vec3<f32>(0.945, 0.895, 0.805);
    var rim_col = vec3<f32>(1.0, 0.97, 0.90);
    var rim_str = 0.20;
    var diff_boost = 0.25;
    var spec_str = 0.0;

    if hit_mat >= 5 {
        fur_grain = 0.0;
        if hit_mat == MAT_COLLAR {
            col = vec3<f32>(0.86, 0.14, 0.18);
            rim_col = vec3<f32>(1.0, 0.48, 0.50);
            rim_str = 0.26;
            diff_boost = 0.30;
            spec_str = 0.12;
        } else if hit_mat == MAT_BELL {
            col = vec3<f32>(0.98, 0.79, 0.24);
            rim_col = vec3<f32>(1.0, 0.97, 0.74);
            rim_str = 0.48;
            diff_boost = 0.34;
            spec_str = 0.55;
            let ts_b = select(1.12, 0.89, skin == 0);
            let bell_c = u.spine[6].xyz * 0.48 + u.spine[4].xyz * 0.52 + u.body_fwd.xyz * (14.1 * ts_b) - u.body_up.xyz * 4.2;
            let by = dot(hit_pos - bell_c, u.body_up.xyz);
            let bx = abs(dot(hit_pos - bell_c, u.body_right.xyz));
            if by < -1.1 && by > -2.3 && bx < 2.2 {
                col = vec3<f32>(0.22, 0.14, 0.04);
                spec_str = 0.0;
            }
        } else if hit_mat == MAT_SCARF {
            let stripe = smoothstep(0.52, 0.86, sin((bl.z + bl.x) * 0.65));
            let knit = sin((bl.x - bl.y) * 2.4) * 0.025;
            col = vec3<f32>(0.28, 0.72, 0.64) + stripe * vec3<f32>(0.60, 0.20, 0.24) + vec3<f32>(knit);
            rim_col = vec3<f32>(0.86, 0.98, 0.95);
            rim_str = 0.24;
            diff_boost = 0.28;
        } else if hit_mat == MAT_SUNGLASSES {
            let sy = hl.y + hsq * 1.6;
            let lx = abs(hl.x) - 7.8;
            let ly = sy - 0.8;
            let in_lens = (hl.z > 19.2) && ((lx * lx) / 36.0 + (ly * ly) / 22.09 < 1.0);
            if in_lens {
                let sheen = smoothstep(1.5, 0.15, abs(lx * 0.75 - ly * 0.65 + 1.2));
                let sheen2 = smoothstep(1.2, 0.2, abs(lx * 0.75 - ly * 0.65 - 2.4)) * 0.35;
                col = vec3<f32>(0.06, 0.075, 0.105) + (sheen + sheen2) * vec3<f32>(0.48, 0.64, 0.82);
                rim_col = vec3<f32>(0.58, 0.82, 1.0);
                rim_str = 0.38;
                diff_boost = 0.16;
                spec_str = 0.45;
            } else {
                col = vec3<f32>(0.90, 0.68, 0.46);
                rim_col = vec3<f32>(1.0, 0.90, 0.72);
                rim_str = 0.44;
                diff_boost = 0.34;
                spec_str = 0.50;
            }
        } else if hit_mat == MAT_ORANGE {
            col = vec3<f32>(0.99, 0.549, 0.102);
            rim_col = vec3<f32>(1.0, 0.84, 0.52);
            rim_str = 0.34;
            diff_boost = 0.30;
            spec_str = 0.24;
        } else if hit_mat == MAT_STEM {
            col = vec3<f32>(0.361, 0.231, 0.118);
            rim_col = vec3<f32>(0.62, 0.48, 0.34);
            rim_str = 0.18;
            diff_boost = 0.22;
            spec_str = 0.05;
        } else if hit_mat == MAT_LEAF {
            col = vec3<f32>(0.278, 0.722, 0.337);
            rim_col = vec3<f32>(0.74, 0.96, 0.70);
            rim_str = 0.28;
            diff_boost = 0.28;
            spec_str = 0.16;
        } else if hit_mat == MAT_GOLD {
            col = vec3<f32>(0.965, 0.784, 0.298);
            rim_col = vec3<f32>(1.0, 0.95, 0.72);
            rim_str = 0.48;
            diff_boost = 0.34;
            spec_str = 0.60;
        } else if hit_mat == MAT_GEM {
            col = vec3<f32>(0.910, 0.231, 0.333);
            rim_col = vec3<f32>(1.0, 0.68, 0.74);
            rim_str = 0.42;
            diff_boost = 0.30;
            spec_str = 0.72;
        } else if hit_mat == MAT_HEADPHONE {
            col = vec3<f32>(0.169, 0.180, 0.208);
            rim_col = vec3<f32>(0.56, 0.60, 0.68);
            rim_str = 0.34;
            diff_boost = 0.24;
            spec_str = 0.22;
        } else if hit_mat == MAT_TONGUE {
            let center_soft = smoothstep(2.4, 0.2, abs(hl.x)) * 0.08;
            col = vec3<f32>(1.0, 0.553 + center_soft, 0.659 + center_soft);
            rim_col = vec3<f32>(1.0, 0.84, 0.88);
            rim_str = 0.32;
            diff_boost = 0.32;
            spec_str = 0.42;
        } else if hit_mat == MAT_FISH {
            let m_fish_s = clamp(u.acc_params.y, 0.0, 1.0);
            let fs_s = 0.25 + 0.75 * m_fish_s;
            let fx0_s = hl.x;
            let fy0_s = (hl.y + hsq * 2.0) + 7.3;
            let fz_s = hl.z - 20.2;
            let fx_s = fx0_s * 0.9903 + fy0_s * 0.1392;
            let fy_s = -fx0_s * 0.1392 + fy0_s * 0.9903;
            let belly_t = smoothstep(1.8 * fs_s, -1.9 * fs_s, fy_s);
            col = mix(vec3<f32>(0.95, 0.66, 0.22), vec3<f32>(0.99, 0.93, 0.80), belly_t);
            let tail_t = smoothstep(-3.8 * fs_s, -6.6 * fs_s, fx_s);
            let dorsal_t = smoothstep(1.4 * fs_s, 2.5 * fs_s, fy_s);
            col = mix(col, vec3<f32>(0.86, 0.50, 0.16), clamp(tail_t + dorsal_t * 0.65, 0.0, 1.0));
            let eye_d = length(vec2<f32>(fx_s - 5.1 * fs_s, fy_s - 0.55 * fs_s));
            if abs(fz_s) > 0.6 * fs_s {
                let eye_m = smoothstep(1.0 * fs_s, 0.58 * fs_s, eye_d);
                col = mix(col, vec3<f32>(0.16, 0.09, 0.05), eye_m);
            }
            rim_col = vec3<f32>(1.0, 0.94, 0.76);
            rim_str = 0.34;
            diff_boost = 0.30;
            spec_str = 0.26;
        } else if hit_mat == MAT_UMBRELLA_TOP {
            // Cozy alternating pastel coral & warm buttercream 8-panel dome (exact same tilted local frame as SDF!)
            let us_u = smoothstep(0.05, 0.92, clamp(u.acc_params.w, 0.0, 1.0));
            let pivot_u = u.head_pos_s.xyz + vec3<f32>(3.0 * us_u, (25.0 + 9.0 * us_u) * u.head_pos_s.w, -1.5);
            let q0_u = hit_pos - pivot_u;
            let ct_u = cos(0.16);
            let st_u = sin(0.16);
            let q_u = vec3<f32>(q0_u.x * ct_u + q0_u.y * st_u, -q0_u.x * st_u + q0_u.y * ct_u, q0_u.z);
            let ang_u = atan2(q_u.z, q_u.x);
            let panel = floor(((ang_u + 3.14159265) / 6.28318530) * 8.0);
            let is_alt = (panel - floor(panel * 0.5) * 2.0) > 0.5;
            let rib_u = smoothstep(0.92, 0.99, abs(sin(ang_u * 4.0)));
            let base_a = vec3<f32>(0.99, 0.62, 0.44);
            let base_b = vec3<f32>(0.99, 0.93, 0.78);
            col = mix(base_a, base_b, select(0.0, 1.0, is_alt));
            col = mix(col, vec3<f32>(0.88, 0.52, 0.36), rib_u * 0.32);
            rim_col = vec3<f32>(1.0, 0.97, 0.90);
            rim_str = 0.32;
            diff_boost = 0.30;
            spec_str = 0.18;
        } else if hit_mat == MAT_UMBRELLA_WOOD {
            col = vec3<f32>(0.54, 0.34, 0.18);
            rim_col = vec3<f32>(0.82, 0.64, 0.42);
            rim_str = 0.22;
            diff_boost = 0.26;
            spec_str = 0.16;
        } else if hit_mat == MAT_GLASSES_FRAME {
            // Sleek matte-satin charcoal-black acetate frame with crisp rim sheen (readable on both coats!)
            col = select(vec3<f32>(0.15, 0.16, 0.19), vec3<f32>(0.07, 0.075, 0.09), skin == 0);
            rim_col = select(vec3<f32>(0.74, 0.80, 0.90), vec3<f32>(0.54, 0.58, 0.66), skin == 0);
            rim_str = select(0.46, 0.34, skin == 0);
            diff_boost = 0.24;
            spec_str = 0.48;
        } else if hit_mat == MAT_BERET {
            // Cozy warm caramel-oatmeal wool felt beret (matte plush texture, great contrast on both coats)
            let felt = (sin(hl.x * 2.4 + hl.z * 1.9) * cos(hl.y * 2.6 - hl.x * 1.1)) * 0.016;
            col = vec3<f32>(0.85, 0.69, 0.51) + vec3<f32>(felt);
            rim_col = vec3<f32>(1.0, 0.94, 0.84);
            rim_str = 0.24;
            diff_boost = 0.28;
            spec_str = 0.03;
        } else if hit_mat == MAT_BERET_TRIM {
            col = vec3<f32>(0.54, 0.35, 0.21);
            rim_col = vec3<f32>(0.86, 0.68, 0.48);
            rim_str = 0.24;
            diff_boost = 0.26;
            spec_str = 0.05;
        } else if hit_mat == MAT_STRAWBERRY {
            // Fresh juicy red strawberry with tiny cream seeds
            let seed_wave = sin(hl.x * 2.9 + hl.y * 1.2) * cos(hl.y * 3.1 - hl.z * 1.6);
            let seed_dot = smoothstep(0.76, 0.94, seed_wave);
            col = mix(vec3<f32>(0.93, 0.20, 0.26), vec3<f32>(1.0, 0.92, 0.66), seed_dot * 0.85);
            rim_col = vec3<f32>(1.0, 0.68, 0.72);
            rim_str = 0.34;
            diff_boost = 0.30;
            spec_str = 0.32;
        } else {
            // MAT_BOW (15)
            col = vec3<f32>(0.96, 0.56, 0.70);
            rim_col = vec3<f32>(1.0, 0.86, 0.91);
            rim_str = 0.30;
            diff_boost = 0.28;
            spec_str = 0.16;
        }
    } else if skin == 0 {
        // Refined Seal-Point Siamese (100% matte fur, spec_str = 0.0, rim_str = 0.20)
        col = vec3<f32>(0.945, 0.895, 0.805) + vec3<f32>(fur_grain);
        rim_col = vec3<f32>(1.0, 0.97, 0.90);
        rim_str = 0.20;
        diff_boost = 0.25;
        if hit_mat == MAT_EAR {
            col = vec3<f32>(0.22, 0.155, 0.125) + vec3<f32>(fur_grain * 0.5);
            rim_col = vec3<f32>(0.60, 0.48, 0.39);
            rim_str = 0.24;
            let front_face = clamp(dot(n, u.head_fwd.xyz), 0.0, 1.0);
            let e_base = select(u.ear_r_base.xyz, u.ear_l_base.xyz, hl.x >= 0.0);
            let e_tip = select(u.ear_r_tip.xyz, u.ear_l_tip.xyz, hl.x >= 0.0);
            let e_axis = e_tip - e_base;
            let eh = clamp(dot(hit_pos - e_base, e_axis) / max(dot(e_axis, e_axis), 1e-4), 0.0, 1.0);
            let inner_ear = smoothstep(0.42, 0.82, front_face) * smoothstep(0.06, 0.26, eh) * smoothstep(0.86, 0.48, eh);
            col = mix(col, vec3<f32>(0.56, 0.40, 0.34), inner_ear * 0.82);
        } else if hit_mat == MAT_LIMB {
            let d_paw_min = min(
                min(length(hit_pos - u.leg_fl_foot.xyz), length(hit_pos - u.leg_fr_foot.xyz)),
                min(length(hit_pos - u.leg_bl_foot.xyz), length(hit_pos - u.leg_br_foot.xyz)),
            );
            let sock = smoothstep(10.5, 4.2, d_paw_min);
            col = mix(col, vec3<f32>(0.21, 0.15, 0.12), sock);
            rim_col = mix(rim_col, vec3<f32>(0.56, 0.45, 0.37), sock);
            rim_str = mix(0.20, 0.24, sock);
        } else if hit_mat == MAT_TAIL {
            let td = length(hit_pos - u.tail[0].xyz);
            let tip_grad = smoothstep(3.0, 15.5, td);
            col = mix(vec3<f32>(0.42, 0.33, 0.27), vec3<f32>(0.19, 0.135, 0.11), tip_grad) + vec3<f32>(fur_grain * 0.4);
            rim_col = vec3<f32>(0.56, 0.45, 0.37);
            rim_str = 0.24;
        } else if hit_mat == MAT_HEAD {
            let r_face = length(vec2<f32>(hl.x * 0.96, hl.y + 0.8));
            let outer_mask = smoothstep(4.5, 13.5, hl.z) * smoothstep(17.5, 9.2, r_face);
            let core_mask = smoothstep(7.2, 15.2, hl.z) * smoothstep(13.8, 5.8, r_face);
            col = mix(col, vec3<f32>(0.46, 0.35, 0.28), outer_mask * 0.55);
            col = mix(col, vec3<f32>(0.195, 0.14, 0.11), core_mask);
            let blush = smoothstep(11.0, 17.0, hl.z) * smoothstep(5.5, 1.5, length(vec2<f32>(abs(hl.x) - 10.2, hl.y + 3.8)));
            col = mix(col, vec3<f32>(0.86, 0.56, 0.52), blush * 0.16);
        } else if hit_mat == MAT_BODY {
            let saddle = smoothstep(-2.5, 6.8, bl.y) * smoothstep(15.0, 4.2, abs(bl.x)) * smoothstep(15.5, -1.5, bl.z);
            col = mix(col, vec3<f32>(0.47, 0.38, 0.31), saddle * 0.70);
            let chest_cream = smoothstep(5.0, 12.5, bl.z) * smoothstep(10.0, 2.0, abs(bl.x)) * smoothstep(-5.0, 2.5, bl.y);
            col = mix(col, vec3<f32>(0.98, 0.945, 0.88), chest_cream * 0.42);
        }
    } else {
        // Refined Chonky Black-Smoke Ghost Tabby (100% matte fur, spec_str = 0.0, rim_str = 0.30)
        col = vec3<f32>(0.215, 0.222, 0.236) + vec3<f32>(fur_grain * 0.9);
        rim_col = vec3<f32>(0.68, 0.71, 0.76);
        rim_str = 0.30;
        diff_boost = 0.26;
        if hit_mat == MAT_LIMB {
            let d_paw_min = min(
                min(length(hit_pos - u.leg_fl_foot.xyz), length(hit_pos - u.leg_fr_foot.xyz)),
                min(length(hit_pos - u.leg_bl_foot.xyz), length(hit_pos - u.leg_br_foot.xyz)),
            );
            let sock = smoothstep(10.0, 4.2, d_paw_min);
            col = mix(col, vec3<f32>(0.058, 0.062, 0.070), sock);
        } else if hit_mat == MAT_EAR {
            col = vec3<f32>(0.095, 0.100, 0.110);
            let front_face = clamp(dot(n, u.head_fwd.xyz), 0.0, 1.0);
            let e_base = select(u.ear_r_base.xyz, u.ear_l_base.xyz, hl.x >= 0.0);
            let e_tip = select(u.ear_r_tip.xyz, u.ear_l_tip.xyz, hl.x >= 0.0);
            let e_axis = e_tip - e_base;
            let eh = clamp(dot(hit_pos - e_base, e_axis) / max(dot(e_axis, e_axis), 1e-4), 0.0, 1.0);
            let inner_ear = smoothstep(0.42, 0.82, front_face) * smoothstep(0.06, 0.26, eh) * smoothstep(0.84, 0.45, eh);
            col = mix(col, vec3<f32>(0.36, 0.34, 0.36), inner_ear * 0.82);
        } else if hit_mat == MAT_TAIL {
            let td = length(hit_pos - u.tail[0].xyz);
            let ring = smoothstep(-0.08, 0.35, sin(td * 0.92));
            let tip = smoothstep(14.5, 21.0, td);
            col = mix(col, vec3<f32>(0.055, 0.058, 0.066), max(ring, tip));
        } else if hit_mat == MAT_HEAD {
            let cheek_dust = smoothstep(2.0, -8.5, hl.y) * smoothstep(6.0, 15.5, abs(hl.x)) * 0.28;
            let muzzle_silver = smoothstep(11.0, 17.5, hl.z) * smoothstep(7.5, 2.2, length(vec2<f32>(hl.x * 0.8, hl.y + 5.2)));
            col += vec3<f32>(0.14, 0.145, 0.158) * cheek_dust;
            col = mix(col, vec3<f32>(0.36, 0.37, 0.395), muzzle_silver * 0.42);
            var m_stripe = 0.0;
            if hl.y > 4.2 && hl.z > 3.5 && abs(hl.x) < 13.0 {
                m_stripe = smoothstep(0.22, 0.62, cos(hl.x * 0.76)) * smoothstep(15.5, 8.0, hl.y);
            }
            var c_stripe = 0.0;
            if hl.y < 2.2 && hl.y > -8.5 && abs(hl.x) > 8.2 {
                c_stripe = smoothstep(0.20, 0.58, sin(hl.y * 0.88));
            }
            col = mix(col, vec3<f32>(0.055, 0.058, 0.066), max(m_stripe, c_stripe));
        } else if hit_mat == MAT_BODY {
            let flank_sheen = smoothstep(5.0, -6.5, bl.y) * 0.46;
            col += vec3<f32>(0.115, 0.122, 0.132) * flank_sheen;
            let spine_s = smoothstep(5.8, 2.0, abs(bl.x)) * smoothstep(3.0, 8.5, bl.y);
            let wave = sin(bl.z * 0.46 + abs(bl.x) * 0.22 + sin(bl.y * 0.28) * 1.0);
            let ribs = smoothstep(0.18, 0.62, wave) * smoothstep(-9.5, -0.5, bl.y);
            let stripe = max(spine_s, ribs * smoothstep(14.0, 6.5, bl.z));
            col = mix(col, vec3<f32>(0.052, 0.056, 0.064), stripe);
            let ruff = smoothstep(4.2, 12.2, bl.z) * smoothstep(10.0, 2.2, abs(bl.x)) * smoothstep(-6.8, 1.5, bl.y) * smoothstep(7.8, 2.2, bl.y);
            col = mix(col, vec3<f32>(0.72, 0.74, 0.77), ruff * 0.74);
        }
    }

    // 1:1 v1 soft 3-point matte velvet lighting + 2-tap AO
    let key_dir = normalize(vec3<f32>(-0.42, 0.72, 0.55));
    let fill_dir = normalize(vec3<f32>(0.65, 0.22, 0.42));
    let ndl_wrap = clamp((dot(n, key_dir) + 0.28) / 1.28, 0.0, 1.0);
    let ndl_fill = clamp(dot(n, fill_dir), 0.0, 1.0) * 0.16;
    let hemi = 0.5 + 0.5 * n.y;
    let ndv = clamp(dot(n, view_dir), 0.0, 1.0);
    let fresnel = pow(1.0 - ndv, 2.55);
    let ao = 0.50 + 0.50 * (ao1 * 0.62 + ao2 * 0.38);

    let shade = (0.68 + ndl_wrap * (diff_boost + 0.06) + ndl_fill + hemi * 0.14) * ao;
    var out_rgb = col * shade + rim_col * (fresnel * rim_str);
    if spec_str > 0.01 {
        let half_v = normalize(key_dir + view_dir);
        let spec = pow(clamp(dot(n, half_v), 0.0, 1.0), 28.0) * spec_str;
        out_rgb += vec3<f32>(1.0, 0.98, 0.94) * spec;
    }
    // 1:1 v1 cozy desk-lamp night warmth slot (default 0.0; Stage C drives live fade)
    let nw = clamp(u.fx_params.y, 0.0, 1.0);
    if nw > 0.001 {
        let lamp_dir = normalize(vec3<f32>(0.75, 0.35, 0.55));
        let lamp_ndl = clamp(dot(n, lamp_dir), 0.0, 1.0);
        let lamp_rim = pow(1.0 - ndv, 2.2) * (0.28 + 0.72 * lamp_ndl);
        let lamp_col = vec3<f32>(1.0, 0.74, 0.42);
        out_rgb = mix(out_rgb, out_rgb * vec3<f32>(1.03, 0.96, 0.86), nw * 0.24) + lamp_col * (lamp_rim * 0.34 * nw);
    }

    // === 1:1 v1 3D Surface-Projected Face (Zero-bulge jewel eyes, nose, :3 smile) ===
    if hit_mat == MAT_HEAD && hl.z > 4.0 {
        let h_len = length(hl) + 1e-5;
        let az = atan2(hl.x, hl.z);
        let el = asin(clamp(hl.y / h_len, -1.0, 1.0));
        let side = select(-1.0, 1.0, az >= 0.0);
        let ev = vec2<f32>((az - side * 0.43) * 21.0, (el - 0.045) * 18.5);
        let eye_r = 5.45;
        let dist_eye = length(ev);

        let eye_open = u.body_right.w;
        let eye_happy = u.body_up.w;
        let pupil_dilate = u.body_fwd.w;
        let mouth_open = u.ear_l_tip.w;
        let mouth_fish = u.acc_params.y;
        let eye_dizzy = clamp(u.acc_params.z, 0.0, 1.0);
        let time_secs = u.render_params.z;
        let eye_look = u.eye_params.xy;

        if dist_eye < eye_r + 2.4 {
            let iris_top = select(vec3<f32>(0.48, 0.62, 0.16), vec3<f32>(0.18, 0.48, 0.84), skin == 0);
            let iris_mid = select(vec3<f32>(0.84, 0.89, 0.40), vec3<f32>(0.46, 0.78, 0.98), skin == 0);
            let iris_glow = select(vec3<f32>(0.95, 0.97, 0.64), vec3<f32>(0.76, 0.94, 1.00), skin == 0);
            let pupil_col = select(vec3<f32>(0.04, 0.045, 0.055), vec3<f32>(0.03, 0.05, 0.10), skin == 0);
            let lid_col = select(vec3<f32>(0.86, 0.90, 0.48), vec3<f32>(0.17, 0.105, 0.08), skin == 0);

            if eye_dizzy > 0.4 {
                // 1:1 v1 golden rotating spiral dizzy eyes
                let ang = atan2(ev.y, ev.x) + time_secs * 7.5 * side;
                let m = smoothstep(eye_r + 0.35, eye_r - 0.55, dist_eye) * smoothstep(0.15, 0.55, sin(dist_eye * 1.85 - ang));
                out_rgb = mix(out_rgb, vec3<f32>(0.96, 0.78, 0.26), m);
            } else if eye_happy > 0.45 {
                let arc_y = cos(clamp(ev.x / (eye_r * 0.95), -1.0, 1.0) * 1.45) * 2.4 - 0.6;
                let m = smoothstep(1.38, 0.48, abs(ev.y - arc_y)) * smoothstep(eye_r, eye_r - 1.1, abs(ev.x));
                out_rgb = mix(out_rgb, lid_col, m);
            } else if eye_open < 0.20 {
                let arc_y = -cos(clamp(ev.x / (eye_r * 0.9), -1.0, 1.0) * 1.4) * 1.8 + 0.4;
                let m = smoothstep(1.28, 0.45, abs(ev.y - arc_y)) * smoothstep(eye_r * 0.95, eye_r * 0.72, abs(ev.x));
                out_rgb = mix(out_rgb, lid_col, m);
            } else {
                let open_s = clamp(eye_open, 0.22, 1.0);
                let ev_s = vec2<f32>(ev.x, ev.y / open_s);
                let d_eye = length(ev_s);

                // Subtle dark feline eyeliner rim around eye socket
                let rim_m = smoothstep(eye_r + 0.95, eye_r + 0.15, d_eye) * smoothstep(eye_r - 0.65, eye_r + 0.15, d_eye);
                out_rgb = mix(out_rgb, vec3<f32>(0.06, 0.05, 0.055), rim_m * 0.65);

                let inside = smoothstep(eye_r + 0.28, eye_r - 0.28, d_eye);
                if inside > 0.01 {
                    let vert_t = clamp((ev_s.y / eye_r) * 0.5 + 0.5, 0.0, 1.0);
                    var iris_col = mix(iris_mid, iris_top, smoothstep(0.35, 0.92, vert_t));
                    let lower_crescent = smoothstep(-0.15, -0.78, ev_s.y / eye_r) * smoothstep(eye_r * 0.98, eye_r * 0.48, d_eye);
                    iris_col = mix(iris_col, iris_glow, lower_crescent * 0.65);
                    let limbal = smoothstep(eye_r * 0.66, eye_r * 0.98, d_eye);
                    iris_col = mix(iris_col, iris_top * 0.52, limbal * 0.58);

                    // Refined dynamic feline pupil:
                    // - low pd (0.25..0.35 relaxed/sunbeam): sleek vertical almond-slit showing jewel iris
                    // - mid pd (0.45..0.60 alert): plump rounded-oval blind-box pupil
                    // - high pd (0.85..0.95 pounce/excited): giant round grape-black boba pupil
                    let pv = vec2<f32>(ev_s.x - eye_look.x * 2.55, ev_s.y - eye_look.y * 2.15);
                    let pd = clamp(pupil_dilate, 0.0, 1.0);
                    let slit_t = smoothstep(0.20, 0.88, pd);
                    let p_width = mix(1.92, 0.92, slit_t);
                    let p_rad = eye_r * mix(0.42, 0.74, slit_t);
                    let d_p = length(vec2<f32>(pv.x * p_width, pv.y * 0.95));
                    let pm = smoothstep(p_rad + 0.26, p_rad - 0.26, d_p);
                    var hcol = mix(iris_col, pupil_col, pm);

                    // Crisp dual starlight catchlights (extra jewel sparkle when pupils dilate!)
                    let glint_boost = mix(0.95, 1.08, slit_t);
                    let spec1 = smoothstep(1.46, 0.38, length(pv + vec2<f32>(1.52, -1.52))) * glint_boost;
                    let spec2 = smoothstep(0.76, 0.18, length(pv + vec2<f32>(-1.28, 1.38))) * 0.70 * glint_boost;
                    hcol = mix(hcol, vec3<f32>(1.0, 1.0, 1.0), clamp(spec1 + spec2, 0.0, 1.0));
                    out_rgb = mix(out_rgb, hcol, inside);
                }
            }
        }

        // Subtle crystal-clear diagonal lens sheen when wearing Scholar Glasses (acc == 8, zero eye occlusion!)
        if i32(u.acc_params.x + 0.5) == 8 && hl.z > 11.5 {
            let ex_g = select(8.6, 8.1, skin == 0);
            let gx = abs(hl.x) - ex_g;
            let gy = (hl.y + hsq * 1.6) - 0.85;
            let g_dist = length(vec2<f32>(gx, gy));
            if g_dist < 5.65 {
                let in_lens_g = smoothstep(5.65, 5.05, g_dist);
                let glint_a = smoothstep(1.35, 0.20, abs(gx * 0.74 - gy * 0.67 + 1.65)) * 0.20;
                let glint_b = smoothstep(0.95, 0.18, abs(gx * 0.74 - gy * 0.67 - 2.15)) * 0.11;
                out_rgb = mix(out_rgb, vec3<f32>(0.92, 0.97, 1.0), in_lens_g * (glint_a + glint_b));
            }
        }

        // Sculpted tiny feline nose + delicate ':3' smile line
        let nv = vec2<f32>(az * 21.0, (el + 0.225) * 18.5);
        if mouth_open > 0.12 {
            let msz = vec2<f32>(2.8 + mouth_open * 2.0, 1.8 + mouth_open * 4.4);
            let mm = smoothstep(1.06, 0.84, length(vec2<f32>(nv.x, nv.y + 2.2) / msz));
            if mm > 0.01 {
                let tongue = smoothstep(0.1, -0.45, (nv.y + 2.2) / msz.y);
                out_rgb = mix(out_rgb, vec3<f32>(0.55 + 0.40 * tongue, 0.12 + 0.38 * tongue, 0.18 + 0.36 * tongue), mm);
            }
        }
        // Keep tiny nose visible even when mouth is slightly open biting a 3D fish!
        if mouth_open <= 0.12 || mouth_fish > 0.05 {
            let nx = abs(nv.x) / (2.05 + clamp(nv.y * 0.32, 0.0, 1.0) * 0.65);
            let ny = (nv.y - 0.15) / 1.35;
            let nm = smoothstep(1.05, 0.68, length(vec2<f32>(nx, ny)));
            if nm > 0.01 {
                var nose_col = select(vec3<f32>(0.09, 0.085, 0.095), vec3<f32>(0.16, 0.11, 0.105), skin == 0);
                let nose_glint = smoothstep(0.75, 0.15, length(nv - vec2<f32>(-0.35, 0.55)));
                nose_col = mix(nose_col, vec3<f32>(0.45, 0.38, 0.38), nose_glint * 0.45);
                out_rgb = mix(out_rgb, nose_col, nm);
            }
        }
        if mouth_open <= 0.12 {
            let mv = vec2<f32>(abs(nv.x) - 1.55, nv.y + 2.05);
            let mouth_arc = abs(length(mv) - 1.65);
            let mouth_mask = smoothstep(0.46, 0.14, mouth_arc) * smoothstep(0.45, -0.35, mv.y) * smoothstep(3.4, 2.6, abs(nv.x));
            let philtrum = smoothstep(0.36, 0.12, abs(nv.x)) * smoothstep(-0.7, -1.2, nv.y) * smoothstep(-2.4, -1.7, nv.y);
            let m_all = max(mouth_mask, philtrum) * 0.52;
            if m_all > 0.01 {
                let m_col = select(vec3<f32>(0.03, 0.03, 0.035), vec3<f32>(0.10, 0.07, 0.06), skin == 0);
                out_rgb = mix(out_rgb, m_col, m_all);
            }
        }
    }

    if portal_open > 0.02 && portal_rim.a > 0.002 {
        let clamped_cat = clamp(out_rgb, vec3<f32>(0.0), vec3<f32>(1.0));
        let fin_rgb = portal_rim.rgb + clamped_cat * (1.0 - portal_rim.a);
        return vec4<f32>(fin_rgb, 1.0);
    }
    return vec4<f32>(clamp(out_rgb, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}

fn project_rig_px(p: vec3<f32>, sin_e: f32, cos_e: f32, scale: f32, cat_sink: f32) -> vec2<f32> {
    let sx = p.x;
    let sy = p.y * cos_e - p.z * sin_e;
    return vec2<f32>(u.view_params.z + sx * scale, u.view_params.w - sy * scale + cat_sink);
}

fn sd_seg_2d(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let l2 = dot(ba, ba);
    if l2 < 1e-4 {
        return length(pa);
    }
    let h = clamp(dot(pa, ba) / l2, 0.0, 1.0);
    return length(pa - ba * h);
}

fn over_premul(top: vec4<f32>, bottom: vec4<f32>) -> vec4<f32> {
    let a = clamp(top.a + bottom.a * (1.0 - top.a), 0.0, 1.0);
    let rgb = clamp(top.rgb + bottom.rgb * (1.0 - top.a), vec3<f32>(0.0), vec3<f32>(a));
    return vec4<f32>(rgb, a);
}

// Floating warm golden angel halo above head (extra_fx.y, zero extra eval_scene calls)
fn eval_angel_halo(px: f32, py: f32, sin_e: f32, cos_e: f32, scale: f32, cat_sink: f32, strength: f32) -> vec4<f32> {
    let t = u.render_params.z;
    let halo_world = u.head_pos_s.xyz + vec3<f32>(0.0, (24.0 + sin(t * 3.6) * 2.2) * u.head_pos_s.w, 0.0);
    let hc_raw = project_rig_px(halo_world, sin_e, cos_e, scale, cat_sink);
    // Keep softly inside top viewport margin so the halo is never hard-clipped
    let hc = vec2<f32>(hc_raw.x, max(hc_raw.y, 13.0 * scale));
    let rx = max(4.0, 16.5 * scale);
    let ry = max(2.0, 5.4 * scale);
    let dv = vec2<f32>((px - hc.x) / rx, (py - hc.y) / ry);
    let ed = length(dv);
    let grad = length(vec2<f32>(dv.x / rx, dv.y / ry)) + 1e-5;
    let ring_px = select(abs(ed - 1.0) * ed / grad, min(rx, ry), ed < 1e-4);
    if ring_px > 12.0 * scale + 5.0 {
        return vec4<f32>(0.0);
    }
    let ring_w = max(1.4, 2.05 * scale);
    let core = smoothstep(ring_w, ring_w * 0.22, ring_px);
    let glow = exp(-ring_px / max(3.5, 5.6 * scale)) * 0.64;
    let ang = atan2(dv.y, dv.x);
    let shimmer = 0.86 + 0.14 * sin(ang * 4.0 - t * 3.4);
    let a = clamp((core * 0.94 + glow) * strength * shimmer, 0.0, 1.0);
    let rgb = mix(vec3<f32>(1.0, 0.80, 0.26), vec3<f32>(1.0, 0.98, 0.86), clamp(core * 0.85, 0.0, 1.0));
    return vec4<f32>(rgb * a, a);
}

// Creamy pink-gold starburst flash around cat (extra_fx.z, CreamBoom phase)
fn eval_paper_boom(px: f32, py: f32, sin_e: f32, cos_e: f32, scale: f32, cat_sink: f32, strength: f32) -> vec4<f32> {
    let boom_c = project_rig_px(u.spine[2].xyz, sin_e, cos_e, scale, cat_sink);
    let dp = vec2<f32>(px - boom_c.x, py - boom_c.y);
    let dist = length(dp);
    let max_r = max(18.0, (44.0 + (1.0 - strength) * 28.0) * scale);
    if dist > max_r * 1.18 {
        return vec4<f32>(0.0);
    }
    let ang = atan2(dp.y, dp.x);
    let star_wave = pow(max(0.0, 0.5 + 0.5 * cos(ang * 8.0 + u.render_params.z * 2.6)), 3.0);
    let ray_r = max_r * (0.48 + 0.52 * star_wave);
    let star_a = smoothstep(ray_r, ray_r * 0.12, dist) * (0.42 + 0.58 * star_wave);
    let ring_r = max_r * (0.35 + (1.0 - strength) * 0.55);
    let ring_a = exp(-abs(dist - ring_r) / max(3.0, 6.0 * scale)) * 0.72;
    let core_a = exp(-dist / max(6.0, 12.0 * scale)) * 0.82;
    let a = clamp((max(star_a, ring_a) * 0.86 + core_a * 0.52) * strength, 0.0, 1.0);
    let t_col = clamp(dist / max_r, 0.0, 1.0);
    let col_inner = vec3<f32>(1.0, 0.97, 0.88);
    let col_mid = vec3<f32>(1.0, 0.84, 0.46);
    let col_outer = vec3<f32>(1.0, 0.68, 0.74);
    let rgb = mix(mix(col_inner, col_mid, smoothstep(0.0, 0.45, t_col)), col_outer, smoothstep(0.42, 1.0, t_col));
    return vec4<f32>(rgb * a, a);
}

// 3D projected skeleton wireframe overlay (extra_fx.x > 0.5, strictly premultiplied, zero eval_scene calls)
fn eval_bones_overlay(px: f32, py: f32, sin_e: f32, cos_e: f32, scale: f32, cat_sink: f32) -> vec4<f32> {
    let p = vec2<f32>(px, py);

    // 1. 7-segment spine + neck-to-head link (crisp cyan)
    var d_spine_seg = 1e5;
    var d_spine_jnt = 1e5;
    var prev_sp = project_rig_px(u.spine[0].xyz, sin_e, cos_e, scale, cat_sink);
    d_spine_jnt = min(d_spine_jnt, length(p - prev_sp));
    for (var i = 1; i < 7; i = i + 1) {
        let cur_sp = project_rig_px(u.spine[i].xyz, sin_e, cos_e, scale, cat_sink);
        d_spine_seg = min(d_spine_seg, sd_seg_2d(p, prev_sp, cur_sp));
        d_spine_jnt = min(d_spine_jnt, length(p - cur_sp));
        prev_sp = cur_sp;
    }
    let head_p = project_rig_px(u.head_pos_s.xyz, sin_e, cos_e, scale, cat_sink);
    d_spine_seg = min(d_spine_seg, sd_seg_2d(p, prev_sp, head_p));

    // 2. 4 two-bone IK limbs: root -> mid -> foot (warm amber gold)
    let fl_r = project_rig_px(u.leg_fl_root.xyz, sin_e, cos_e, scale, cat_sink);
    let fl_m = project_rig_px(u.leg_fl_mid.xyz, sin_e, cos_e, scale, cat_sink);
    let fl_f = project_rig_px(u.leg_fl_foot.xyz, sin_e, cos_e, scale, cat_sink);

    let fr_r = project_rig_px(u.leg_fr_root.xyz, sin_e, cos_e, scale, cat_sink);
    let fr_m = project_rig_px(u.leg_fr_mid.xyz, sin_e, cos_e, scale, cat_sink);
    let fr_f = project_rig_px(u.leg_fr_foot.xyz, sin_e, cos_e, scale, cat_sink);

    let bl_r = project_rig_px(u.leg_bl_root.xyz, sin_e, cos_e, scale, cat_sink);
    let bl_m = project_rig_px(u.leg_bl_mid.xyz, sin_e, cos_e, scale, cat_sink);
    let bl_f = project_rig_px(u.leg_bl_foot.xyz, sin_e, cos_e, scale, cat_sink);

    let br_r = project_rig_px(u.leg_br_root.xyz, sin_e, cos_e, scale, cat_sink);
    let br_m = project_rig_px(u.leg_br_mid.xyz, sin_e, cos_e, scale, cat_sink);
    let br_f = project_rig_px(u.leg_br_foot.xyz, sin_e, cos_e, scale, cat_sink);

    let d_leg_seg = min(
        min(min(sd_seg_2d(p, fl_r, fl_m), sd_seg_2d(p, fl_m, fl_f)), min(sd_seg_2d(p, fr_r, fr_m), sd_seg_2d(p, fr_m, fr_f))),
        min(min(sd_seg_2d(p, bl_r, bl_m), sd_seg_2d(p, bl_m, bl_f)), min(sd_seg_2d(p, br_r, br_m), sd_seg_2d(p, br_m, br_f))),
    );
    let d_leg_jnt = min(
        min(min(length(p - fl_r), min(length(p - fl_m), length(p - fl_f))), min(length(p - fr_r), min(length(p - fr_m), length(p - fr_f)))),
        min(min(length(p - bl_r), min(length(p - bl_m), length(p - bl_f))), min(length(p - br_r), min(length(p - br_m), length(p - br_f)))),
    );

    // 3. 14-segment spring tail chain (mint cyan, runtime loop bound prevents FXC unroll bloat)
    let n_tail = clamp(i32(u.render_params.w), 0, 13);
    var d_tail_seg = 1e5;
    var d_tail_jnt = 1e5;
    var prev_tp = project_rig_px(u.tail[0].xyz, sin_e, cos_e, scale, cat_sink);
    d_tail_jnt = min(d_tail_jnt, length(p - prev_tp));
    for (var i = 0; i < n_tail; i = i + 1) {
        let cur_tp = project_rig_px(u.tail[i + 1].xyz, sin_e, cos_e, scale, cat_sink);
        d_tail_seg = min(d_tail_seg, sd_seg_2d(p, prev_tp, cur_tp));
        d_tail_jnt = min(d_tail_jnt, length(p - cur_tp));
        prev_tp = cur_tp;
    }

    // 4. Head & ear links/nodes (coral rose-gold)
    let el_b = project_rig_px(u.ear_l_base.xyz, sin_e, cos_e, scale, cat_sink);
    let el_t = project_rig_px(u.ear_l_tip.xyz, sin_e, cos_e, scale, cat_sink);
    let er_b = project_rig_px(u.ear_r_base.xyz, sin_e, cos_e, scale, cat_sink);
    let er_t = project_rig_px(u.ear_r_tip.xyz, sin_e, cos_e, scale, cat_sink);
    let d_head_seg = min(
        min(sd_seg_2d(p, head_p, el_b), sd_seg_2d(p, el_b, el_t)),
        min(sd_seg_2d(p, head_p, er_b), sd_seg_2d(p, er_b, er_t)),
    );
    let d_head_jnt = min(
        length(p - head_p) * 0.85,
        min(min(length(p - el_b), length(p - el_t)), min(length(p - er_b), length(p - er_t))),
    );

    // Pick closest bone group for crisp non-muddy coloration
    let c_spine = vec3<f32>(0.18, 0.92, 1.00);
    let c_leg = vec3<f32>(1.00, 0.78, 0.24);
    let c_tail = vec3<f32>(0.36, 0.98, 0.76);
    let c_head = vec3<f32>(1.00, 0.56, 0.72);

    var d_seg = d_spine_seg;
    var seg_col = c_spine;
    if d_leg_seg < d_seg {
        d_seg = d_leg_seg;
        seg_col = c_leg;
    }
    if d_tail_seg < d_seg {
        d_seg = d_tail_seg;
        seg_col = c_tail;
    }
    if d_head_seg < d_seg {
        d_seg = d_head_seg;
        seg_col = c_head;
    }

    var d_jnt = d_spine_jnt;
    var jnt_col = c_spine;
    if d_leg_jnt < d_jnt {
        d_jnt = d_leg_jnt;
        jnt_col = c_leg;
    }
    if d_tail_jnt < d_jnt {
        d_jnt = d_tail_jnt;
        jnt_col = c_tail;
    }
    if d_head_jnt < d_jnt {
        d_jnt = d_head_jnt;
        jnt_col = c_head;
    }

    let line_w = max(0.85, 1.12 * scale);
    let joint_r = max(1.90, 2.35 * scale);
    if d_seg > line_w + 2.2 && d_jnt > joint_r + 2.2 {
        return vec4<f32>(0.0);
    }

    // Subtle dark backing halo keeps thin bones legible on both cream Siamese & dark SmokyTabby
    let halo_seg = smoothstep(line_w + 1.8, line_w + 0.35, d_seg) * 0.56;
    let halo_jnt = smoothstep(joint_r + 1.7, joint_r + 0.30, d_jnt) * 0.66;
    let halo_a = max(halo_seg, halo_jnt);
    var res = vec4<f32>(vec3<f32>(0.04, 0.08, 0.14) * halo_a, halo_a);

    let line_a = smoothstep(line_w + 0.50, line_w - 0.35, d_seg) * 0.92;
    if line_a > 0.002 {
        res = over_premul(vec4<f32>(seg_col * line_a, line_a), res);
    }

    let jnt_a = smoothstep(joint_r + 0.45, joint_r - 0.35, d_jnt) * 0.96;
    if jnt_a > 0.002 {
        let core = smoothstep(joint_r * 0.58, joint_r * 0.16, d_jnt);
        let fin_jnt_col = mix(jnt_col, vec3<f32>(1.0, 1.0, 1.0), core * 0.85);
        res = over_premul(vec4<f32>(fin_jnt_col * jnt_a, jnt_a), res);
    }
    return res;
}

@fragment
fn fs_main(@builtin(position) frag_coord: vec4<f32>) -> @location(0) vec4<f32> {
    // Pass 1 of 2-Pass 4x SSAA: evaluate ONCE at 2x resolution.
    let px = frag_coord.x * 0.5;
    let py = frag_coord.y * 0.5;
    var s = eval_sample(px, py);

    let sin_e = sin(CAMERA_ELEV_RAD);
    let cos_e = cos(CAMERA_ELEV_RAD);
    let scale = u.render_params.x;
    let cat_sink = max(0.0, u.fx_params.w);

    let halo_str = clamp(u.extra_fx.y, 0.0, 1.0);
    if halo_str > 0.02 {
        let halo = eval_angel_halo(px, py, sin_e, cos_e, scale, cat_sink, halo_str);
        s = over_premul(halo, s);
    }

    let boom_str = clamp(u.extra_fx.z, 0.0, 1.0);
    if boom_str > 0.02 {
        let boom = eval_paper_boom(px, py, sin_e, cos_e, scale, cat_sink, boom_str);
        s = over_premul(boom, s);
    }

    if u.extra_fx.x > 0.5 {
        let bones = eval_bones_overlay(px, py, sin_e, cos_e, scale, cat_sink);
        s = over_premul(bones, s);
    }

    let a = clamp(s.a, 0.0, 1.0);
    let rgb = clamp(s.rgb, vec3<f32>(0.0), vec3<f32>(a));
    return vec4<f32>(rgb, a);
}
