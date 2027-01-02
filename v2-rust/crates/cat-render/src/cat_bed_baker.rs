//! Offline CPU 3D SDF raymarching baker for cat beds (zero external images, 2×2 SSAA).
//!
//! 1:1 port of v1 `src/CatBedSdfBaker.cs` + catalog/layout metrics from
//! `src/Types.cs`, `src/CatOverlayForm.Tray.cs`, and `src/CatBoxForm.cs`.
//!
//! Produces two premultiplied RGBA8 (`r, g, b <= a`) layers ready for direct upload
//! as `wgpu::Texture` (`Rgba8Unorm`):
//! - `back_rgba`: contact shadow + full 3D sculpt + multi-step AO recess + 3.65px die-cut white sticker outline
//! - `front_rgba`: ONLY front rim/lip pixels (`hit.z > z_split`, strictly excluding `MAT_INNER_CUSHION`
//!   so the inner cushion never covers the cat's paws, and strictly clipping `CatTree` below 2F floor `y = 86.0`)
//!   with zero hard white cut-line across the cat's belly.
//!
//! Depends only on `glam` and `std`. Multi-threaded scanline baking uses `std::thread::scope`.

use std::collections::{HashMap, VecDeque};
use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};

const ELEV_DEG: f32 = 24.0;
const SCALE_MIN: f32 = 0.50;
const SCALE_MAX: f32 = 2.50;
/// Safe upper bound per axis for baked cat bed RGBA canvases (770×585 max at `SCALE_MAX = 2.50`).
const MAX_BAKE_CANVAS_DIM: u32 = 1024;
const NIGHT_BUCKET_STEPS: f32 = 4.0;
const CAT_FOOT_PLANE_OFFSET: f32 = 32.0;
const BASE_DRAG_GUARD_OFFSET: f32 = 20.0;
const CANVAS_BOTTOM_MARGIN: f32 = 28.0;
const CAT_TREE_SECOND_FLOOR_WORLD_Y: f32 = 86.0;

const MAT_BASE: u8 = 0;
const MAT_INNER_CUSHION: u8 = 1;
const MAT_WOOD: u8 = 2;
const MAT_SISAL: u8 = 3;
const MAT_LEAF: u8 = 4;
const MAT_STEM: u8 = 5;
const MAT_POM: u8 = 6;
const MAT_PEEL_INNER: u8 = 7;

/// 3D SDF cat bed skin catalog (1:1 aligned with v1 `CatBedSkin`).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CatBedSkin {
    /// ☁️ 奶油云朵软垫窝 (free)
    CloudCushion = 0,
    /// ⛺ 日式暖木小帐篷 (10 fish treats)
    WoodTent = 1,
    /// 🍊 软糯大橘子窝 (14 fish treats)
    FruitJelly = 2,
    /// 🌳 迷你双层猫爬架 (20 fish treats)
    CatTree = 3,
}

impl CatBedSkin {
    /// All supported skins in catalog display order.
    pub const ALL: [CatBedSkin; 4] = [
        CatBedSkin::CloudCushion,
        CatBedSkin::WoodTent,
        CatBedSkin::FruitJelly,
        CatBedSkin::CatTree,
    ];

    /// Fish treat unlock cost (`0` = free default).
    #[inline]
    pub const fn price(self) -> u32 {
        match self {
            CatBedSkin::CloudCushion => 0,
            CatBedSkin::WoodTent => 10,
            CatBedSkin::FruitJelly => 14,
            CatBedSkin::CatTree => 20,
        }
    }

    /// Whether this skin is unlocked by default.
    #[inline]
    pub const fn is_free(self) -> bool {
        self.price() == 0
    }

    /// Full Chinese display name (matching v1 `CatOverlayForm.GetBedSkinDisplayName`).
    #[inline]
    pub const fn display_name(self) -> &'static str {
        match self {
            CatBedSkin::CloudCushion => "☁️ 奶油云朵软垫窝",
            CatBedSkin::WoodTent => "⛺ 日式暖木小帐篷",
            CatBedSkin::FruitJelly => "🍊 软糯大橘子窝",
            CatBedSkin::CatTree => "🌳 迷你双层猫爬架",
        }
    }

    /// Short Chinese card label (matching v1 `CatOverlayForm.GetBedSkinShortName`).
    #[inline]
    pub const fn short_name(self) -> &'static str {
        match self {
            CatBedSkin::CloudCushion => "奶油云朵窝",
            CatBedSkin::WoodTent => "暖木小帐篷",
            CatBedSkin::FruitJelly => "大橘子窝",
            CatBedSkin::CatTree => "双层猫爬架",
        }
    }

    /// Full English display name.
    #[inline]
    pub const fn display_name_en(self) -> &'static str {
        match self {
            CatBedSkin::CloudCushion => "☁️ Cloud Cushion Bed",
            CatBedSkin::WoodTent => "⛺ Warm Wood Tent",
            CatBedSkin::FruitJelly => "🍊 Tangerine Jelly Bed",
            CatBedSkin::CatTree => "🌳 Mini 2-Tier Cat Tree",
        }
    }

    /// Short English card label.
    #[inline]
    pub const fn short_name_en(self) -> &'static str {
        match self {
            CatBedSkin::CloudCushion => "Cloud Bed",
            CatBedSkin::WoodTent => "Wood Tent",
            CatBedSkin::FruitJelly => "Orange Bed",
            CatBedSkin::CatTree => "Cat Tree",
        }
    }

    /// Stable config serialization identifier matching v1 enum names.
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            CatBedSkin::CloudCushion => "CloudCushion",
            CatBedSkin::WoodTent => "WoodTent",
            CatBedSkin::FruitJelly => "FruitJelly",
            CatBedSkin::CatTree => "CatTree",
        }
    }

    /// Case-insensitive parser matching v1 `ParseBedSkin`.
    pub fn from_name(name: &str) -> Option<Self> {
        if name.eq_ignore_ascii_case("CloudCushion") {
            Some(CatBedSkin::CloudCushion)
        } else if name.eq_ignore_ascii_case("WoodTent") {
            Some(CatBedSkin::WoodTent)
        } else if name.eq_ignore_ascii_case("FruitJelly") {
            Some(CatBedSkin::FruitJelly)
        } else if name.eq_ignore_ascii_case("CatTree") {
            Some(CatBedSkin::CatTree)
        } else {
            None
        }
    }
}

/// Cat bed capacity layout mode (1:1 aligned with v1 `CatBedLayout`).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CatBedLayout {
    /// Follow single/dual cat mode automatically.
    Auto = 0,
    /// Always use the single-cat bed sculpt.
    Single = 1,
    /// Always use the double-cat bed sculpt.
    Double = 2,
}

impl CatBedLayout {
    pub const ALL: [CatBedLayout; 3] = [
        CatBedLayout::Auto,
        CatBedLayout::Single,
        CatBedLayout::Double,
    ];

    /// Resolves whether the double-room sculpt should be used.
    #[inline]
    pub const fn resolve_is_double(self, dual_cat_enabled: bool) -> bool {
        matches!(self, CatBedLayout::Double)
            || (matches!(self, CatBedLayout::Auto) && dual_cat_enabled)
    }

    /// Chinese label matching v1 `GetBedLayoutLabel`.
    #[inline]
    pub const fn label_zh(self) -> &'static str {
        match self {
            CatBedLayout::Auto => "自动（跟随单双猫）",
            CatBedLayout::Single => "单人间",
            CatBedLayout::Double => "双人间",
        }
    }

    /// English label matching v1 `GetBedLayoutLabel`.
    #[inline]
    pub const fn label_en(self) -> &'static str {
        match self {
            CatBedLayout::Auto => "Auto (Follow Cats)",
            CatBedLayout::Single => "Single",
            CatBedLayout::Double => "Double",
        }
    }

    /// Stable config serialization identifier matching v1 enum names.
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            CatBedLayout::Auto => "Auto",
            CatBedLayout::Single => "Single",
            CatBedLayout::Double => "Double",
        }
    }

    /// Case-insensitive parser matching v1 `ParseBedLayout`.
    pub fn from_name(name: &str) -> Option<Self> {
        if name.eq_ignore_ascii_case("Auto") {
            Some(CatBedLayout::Auto)
        } else if name.eq_ignore_ascii_case("Single") {
            Some(CatBedLayout::Single)
        } else if name.eq_ignore_ascii_case("Double") {
            Some(CatBedLayout::Double)
        } else {
            None
        }
    }
}

/// Exact geometric metrics for placing the bed canvas, seating cats flush inside the
/// sculpt without interpenetration, and protecting the bottom drag strip.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BedGeometryMetrics {
    /// Baked texture width in pixels.
    pub width: u32,
    /// Baked texture height in pixels.
    pub height: u32,
    /// Effective quantized scale (`scale_bucket / 20.0`, clamped to `[0.50, 2.50]`).
    pub scale: f32,
    /// World-to-canvas bake scale (`scale * 0.95`, clamped floor `0.25` during raymarch).
    pub bake_scale: f32,
    /// Visual bed width in pixels (1:1 from v1 `CatBoxForm.GetBedWidth`).
    pub bed_width: f32,
    /// Visual bed body height in pixels (1:1 from v1 `CatBoxForm.GetBedBodyHeight`).
    pub bed_body_height: f32,
    /// Horizontal center of the sculpt inside the baked canvas (pixels).
    pub center_x: f32,
    /// Ground line Y coordinate (`y_world = 0`) inside the baked canvas (pixels from top).
    pub bottom_y: f32,
    /// Single-cat world-space seat coordinates (for `CatTree`, matches slot 0 = 2F dish).
    pub seat_single_world: Vec3,
    /// Single-cat canvas-space cat center anchor (includes v1 `-32 * scale` foot-plane offset).
    pub seat_single_canvas: Vec2,
    /// Single-cat canvas-space foot-plane anchor (`bottom_y - proj_y`).
    pub seat_single_foot_canvas: Vec2,
    /// Slot 0 world seat (double left bed, or `CatTree` 2F lookout dish).
    pub seat_slot0_world: Vec3,
    /// Slot 1 world seat (double right bed, or `CatTree` 1F arched cave).
    pub seat_slot1_world: Vec3,
    /// Slot 0 canvas-space cat center anchor (includes `-32 * scale` foot-plane offset).
    pub seat_slot0_canvas: Vec2,
    /// Slot 1 canvas-space cat center anchor (includes `-32 * scale` foot-plane offset).
    pub seat_slot1_canvas: Vec2,
    /// Slot 0 canvas-space foot-plane anchor.
    pub seat_slot0_foot_canvas: Vec2,
    /// Slot 1 canvas-space foot-plane anchor.
    pub seat_slot1_foot_canvas: Vec2,
    /// World-space Z threshold separating `back_rgba` and `front_rgba`.
    pub front_split_z: f32,
    /// World-space Y ceiling above which `CatTree`'s `front_rgba` MUST remain transparent.
    pub cat_tree_second_floor_y: Option<f32>,
    /// Projected front lip occlusion height above `bottom_y` in pixels.
    pub front_lip_height: f32,
    /// Protected bottom drag-handle strip height above `bottom_y` (`20.0 * scale` px).
    pub base_drag_guard_height: f32,
}

impl BedGeometryMetrics {
    /// Computes canonical metrics matching v1 `CatBoxForm.ComputeCanvasSize` and `CatBedSdfBaker.GetOrBake`.
    pub fn compute(skin: CatBedSkin, is_double: bool, scale: f32) -> Self {
        let bucket = scale_bucket(scale);
        let eff_scale = bucket as f32 / 20.0;
        let (width, height) = compute_canvas_size(skin, is_double, eff_scale);
        let center_x = width as f32 * 0.5;
        let bottom_y = height as f32 - CANVAS_BOTTOM_MARGIN * eff_scale;
        Self::from_canvas(skin, is_double, width, height, eff_scale, center_x, bottom_y)
    }

    /// Computes metrics for an explicit canvas geometry (used by previews and custom bakes).
    pub fn from_canvas(
        skin: CatBedSkin,
        is_double: bool,
        width: u32,
        height: u32,
        scale: f32,
        center_x: f32,
        bottom_y: f32,
    ) -> Self {
        let clamped_scale = scale.clamp(SCALE_MIN, SCALE_MAX);
        let bake_scale = (scale * 0.95).max(0.25);
        let bed_width = get_bed_width(skin, is_double, clamped_scale);
        let bed_body_height = get_bed_body_height(skin, is_double, clamped_scale);

        let seat_single_world = get_world_seat(skin, false, 0);
        let seat_slot0_world = get_world_seat(skin, is_double, 0);
        let seat_slot1_world = get_world_seat(skin, is_double, 1);

        let (seat_single_canvas, seat_single_foot_canvas) =
            project_seat_to_canvas(seat_single_world, center_x, bottom_y, scale, bake_scale);
        let (seat_slot0_canvas, seat_slot0_foot_canvas) =
            project_seat_to_canvas(seat_slot0_world, center_x, bottom_y, scale, bake_scale);
        let (seat_slot1_canvas, seat_slot1_foot_canvas) =
            project_seat_to_canvas(seat_slot1_world, center_x, bottom_y, scale, bake_scale);

        let cos_elev = ELEV_DEG.to_radians().cos();
        let lip_world_y = get_front_lip_world_y(skin);
        let front_lip_height = lip_world_y * cos_elev * bake_scale;
        let front_split_z = get_front_split_z(skin, is_double);
        let cat_tree_second_floor_y = if skin == CatBedSkin::CatTree {
            Some(CAT_TREE_SECOND_FLOOR_WORLD_Y)
        } else {
            None
        };

        Self {
            width,
            height,
            scale,
            bake_scale,
            bed_width,
            bed_body_height,
            center_x,
            bottom_y,
            seat_single_world,
            seat_single_canvas,
            seat_single_foot_canvas,
            seat_slot0_world,
            seat_slot1_world,
            seat_slot0_canvas,
            seat_slot1_canvas,
            seat_slot0_foot_canvas,
            seat_slot1_foot_canvas,
            front_split_z,
            cat_tree_second_floor_y,
            front_lip_height,
            base_drag_guard_height: BASE_DRAG_GUARD_OFFSET * clamped_scale,
        }
    }

    /// World-space seat coordinates for `slot_index` (`0` = primary/left/2F, `1` = secondary/right/1F).
    #[inline]
    pub const fn seat_world(&self, slot_index: usize) -> Vec3 {
        if slot_index == 1 {
            self.seat_slot1_world
        } else {
            self.seat_slot0_world
        }
    }

    /// Canvas-space cat center anchor for `slot_index` (includes v1 `-32 * scale` foot-plane offset).
    #[inline]
    pub const fn seat_canvas(&self, slot_index: usize) -> Vec2 {
        if slot_index == 1 {
            self.seat_slot1_canvas
        } else {
            self.seat_slot0_canvas
        }
    }

    /// Canvas-space foot-plane anchor for `slot_index` (`bottom_y - proj_y`).
    #[inline]
    pub const fn seat_foot_canvas(&self, slot_index: usize) -> Vec2 {
        if slot_index == 1 {
            self.seat_slot1_foot_canvas
        } else {
            self.seat_slot0_foot_canvas
        }
    }

    /// Vertical Y offset from canvas bottom to the ground contact line (`28 * scale`).
    #[inline]
    pub fn window_bottom_overhang(&self) -> f32 {
        CANVAS_BOTTOM_MARGIN * self.scale.clamp(SCALE_MIN, SCALE_MAX)
    }

    /// Picks the best unoccupied seat slot for a dropped cat in canvas-space coordinates
    /// (1:1 port of v1 `CatBoxForm.PickDropSlot`).
    pub fn pick_drop_slot(
        &self,
        skin: CatBedSkin,
        is_double: bool,
        drop_x: f32,
        drop_y: f32,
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
                if skin == CatBedSkin::CatTree {
                    let mid_y = (self.seat_slot0_canvas.y + self.seat_slot1_canvas.y) * 0.5;
                    Some(if drop_y <= mid_y { 0 } else { 1 })
                } else {
                    let mid_x = (self.seat_slot0_canvas.x + self.seat_slot1_canvas.x) * 0.5;
                    Some(if drop_x <= mid_x { 0 } else { 1 })
                }
            }
        }
    }
}

/// Premultiplied RGBA8 baked dual-layer cat bed ready for GPU texture upload.
#[derive(Debug, Clone)]
pub struct BakedCatBed {
    pub width: u32,
    pub height: u32,
    /// Back layer (contact shadow + sculpt + AO + 3.65px white sticker border), `width * height * 4` bytes, premul RGBA8.
    pub back_rgba: Vec<u8>,
    /// Front lip occlusion layer (excludes `MAT_INNER_CUSHION`; empty when `build_front_layer == false`), premul RGBA8.
    pub front_rgba: Vec<u8>,
    /// Geometry and seating anchor metrics aligned with the baked pixels.
    pub metrics: BedGeometryMetrics,
}

/// Cache key quantized to avoid redundant re-bakes on minor slider/night-fade jitter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CatBedCacheKey {
    pub skin: CatBedSkin,
    pub is_double: bool,
    pub scale_bucket: i32,
    pub night_bucket: u8,
}

impl CatBedCacheKey {
    /// Builds a quantized key matching `0.05` scale steps and smooth 5-level night-lamp warmth (`0..=4`).
    #[inline]
    pub fn from_params(skin: CatBedSkin, is_double: bool, scale: f32, night_warmth: f32) -> Self {
        Self {
            skin,
            is_double,
            scale_bucket: scale_bucket(scale),
            night_bucket: night_bucket(night_warmth),
        }
    }
}

/// Bounded LRU cache for baked 3D SDF cat beds keyed by `(skin, is_double, scale_bucket, night_bucket)`.
#[derive(Debug)]
pub struct CatBedBakeCache {
    max_entries: usize,
    entries: HashMap<CatBedCacheKey, BakedCatBed>,
    order: VecDeque<CatBedCacheKey>,
}

impl Default for CatBedBakeCache {
    fn default() -> Self {
        Self::new(16)
    }
}

impl CatBedBakeCache {
    /// Creates a bounded LRU cache (`max_entries` is clamped to at least `1`).
    pub fn new(max_entries: usize) -> Self {
        let cap = max_entries.max(1);
        Self {
            max_entries: cap,
            entries: HashMap::with_capacity(cap),
            order: VecDeque::with_capacity(cap),
        }
    }

    /// Builds the exact quantized cache key (`skin`, `is_double`, `scale_bucket`, `night_bucket`)
    /// so external callers (`cat-app`) can detect scale/night re-bake transitions without re-implementing bucketing.
    #[inline]
    pub fn make_key(
        skin: CatBedSkin,
        is_double: bool,
        scale: f32,
        night_warmth: f32,
    ) -> CatBedCacheKey {
        CatBedCacheKey::from_params(skin, is_double, scale, night_warmth)
    }

    /// Returns a cached bake (promoting it as most-recently-used) or bakes and inserts it.
    pub fn get_or_bake(
        &mut self,
        skin: CatBedSkin,
        is_double: bool,
        scale: f32,
        night_warmth: f32,
    ) -> &BakedCatBed {
        self.get_or_bake_with_key(skin, is_double, scale, night_warmth)
            .1
    }

    /// Returns `(CatBedCacheKey, &BakedCatBed)` so callers can store the exact key (including `night_bucket`).
    pub fn get_or_bake_with_key(
        &mut self,
        skin: CatBedSkin,
        is_double: bool,
        scale: f32,
        night_warmth: f32,
    ) -> (CatBedCacheKey, &BakedCatBed) {
        let key = CatBedCacheKey::from_params(skin, is_double, scale, night_warmth);
        if self.entries.contains_key(&key) {
            self.touch(&key);
            return (key, self.entries.get(&key).expect("entry checked present"));
        }

        let eff_scale = key.scale_bucket as f32 / 20.0;
        let eff_night = (key.night_bucket as f32 / NIGHT_BUCKET_STEPS).clamp(0.0, 1.0);
        let baked = bake_cat_bed(skin, is_double, eff_scale, eff_night);

        if self.entries.len() >= self.max_entries {
            if let Some(evicted) = self.order.pop_front() {
                self.entries.remove(&evicted);
            }
        }
        self.order.push_back(key);
        (key, self.entries.entry(key).or_insert(baked))
    }

    /// Looks up a cached entry by exact key, promoting it as most-recently-used on hit.
    pub fn get(&mut self, key: &CatBedCacheKey) -> Option<&BakedCatBed> {
        if self.entries.contains_key(key) {
            self.touch(key);
            self.entries.get(key)
        } else {
            None
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    #[inline]
    pub fn capacity(&self) -> usize {
        self.max_entries
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
    }

    fn touch(&mut self, key: &CatBedCacheKey) {
        if let Some(pos) = self.order.iter().position(|k| k == key) {
            if pos + 1 != self.order.len() {
                let k = self.order.remove(pos).expect("position in bounds");
                self.order.push_back(k);
            }
        }
    }
}

/// Quantizes `scale` into `0.05` buckets over `[0.50, 2.50]` (`10..=50`).
#[inline]
pub fn scale_bucket(scale: f32) -> i32 {
    (scale.clamp(SCALE_MIN, SCALE_MAX) * 20.0).round() as i32
}

/// Quantizes `night_warmth` into 5 smooth night-lamp steps (`0..=4` for `0.00, 0.25, 0.50, 0.75, 1.00`)
/// so evening desk-lamp glow fades in smoothly while avoiding per-frame re-bake jitter.
#[inline]
pub fn night_bucket(night_warmth: f32) -> u8 {
    (night_warmth.clamp(0.0, 1.0) * NIGHT_BUCKET_STEPS).round() as u8
}

/// Returns world-space seat coordinates `(x, y, z)` for flush cat placement
/// (1:1 port of v1 `CatBedSdfBaker.GetWorldSeat`).
#[inline]
pub const fn get_world_seat(skin: CatBedSkin, is_double: bool, slot_index: usize) -> Vec3 {
    let slot = if slot_index == 1 { 1 } else { 0 };
    if matches!(skin, CatBedSkin::CatTree) {
        if slot == 0 {
            // 2F creamy round lookout dish (unobstructed!)
            return Vec3::new(if is_double { 28.0 } else { 0.0 }, 94.0, 0.0);
        }
        // 1F warm arched plush cave interior
        return Vec3::new(if is_double { -28.0 } else { 0.0 }, 10.0, -2.0);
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
    Vec3::new(wx, wy, -2.0)
}

/// Vertical world-Y threshold above which `CatTree`'s `front_rgba` stays 100% transparent.
#[inline]
pub const fn cat_tree_second_floor_world_y() -> f32 {
    CAT_TREE_SECOND_FLOOR_WORLD_Y
}

/// Canonical canvas dimensions matching v1 `CatBoxForm.ComputeCanvasSize`.
pub fn compute_canvas_size(skin: CatBedSkin, is_double: bool, scale: f32) -> (u32, u32) {
    let s = scale.clamp(SCALE_MIN, SCALE_MAX);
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
        min_w.max((raw_w * bs).ceil() as u32).min(MAX_BAKE_CANVAS_DIM),
        min_h.max((raw_h * bs).ceil() as u32).min(MAX_BAKE_CANVAS_DIM),
    )
}

/// Bakes both `back_rgba` and `front_rgba` layers at canonical canvas size for `skin`/`is_double`/`scale`.
pub fn bake_cat_bed(
    skin: CatBedSkin,
    is_double: bool,
    scale: f32,
    night_warmth: f32,
) -> BakedCatBed {
    let metrics = BedGeometryMetrics::compute(skin, is_double, scale);
    bake_cat_bed_with_options(
        skin,
        is_double,
        metrics.width,
        metrics.height,
        metrics.scale,
        metrics.center_x,
        metrics.bottom_y,
        night_warmth,
        true,
    )
}

/// Bakes a back-layer-only thumbnail preview auto-fitted to `(width, height)`
/// (1:1 port of v1 `CatBedSdfBaker.BakePreview`).
pub fn bake_cat_bed_preview(
    skin: CatBedSkin,
    is_double: bool,
    width: u32,
    height: u32,
    night_warmth: f32,
) -> BakedCatBed {
    let w = width.clamp(32, MAX_BAKE_CANVAS_DIM);
    let h = height.clamp(28, MAX_BAKE_CANVAS_DIM);
    let (world_w, world_h) = match skin {
        CatBedSkin::WoodTent => (if is_double { 174.0 } else { 122.0 }, if is_double { 124.0 } else { 118.0 }),
        CatBedSkin::FruitJelly => (if is_double { 172.0 } else { 116.0 }, if is_double { 108.0 } else { 100.0 }),
        CatBedSkin::CatTree => (if is_double { 168.0 } else { 124.0 }, 152.0),
        CatBedSkin::CloudCushion => (if is_double { 188.0 } else { 122.0 }, 82.0),
    };
    let fit_scale = ((w as f32 * 0.86) / world_w).min((h as f32 * 0.84) / world_h) / 0.95;
    let cx = w as f32 * 0.5;
    let bottom_y = h as f32 * 0.87;
    bake_cat_bed_with_options(skin, is_double, w, h, fit_scale, cx, bottom_y, night_warmth, false)
}

/// Core 3D SDF offline baker (2×2 SSAA, parallel scanlines, 3.65px die-cut white sticker border).
#[allow(clippy::too_many_arguments)]
pub fn bake_cat_bed_with_options(
    skin: CatBedSkin,
    is_double: bool,
    width: u32,
    height: u32,
    scale: f32,
    center_x: f32,
    bottom_y: f32,
    night_warmth: f32,
    build_front_layer: bool,
) -> BakedCatBed {
    let w = width.clamp(1, MAX_BAKE_CANVAS_DIM) as usize;
    let h = height.clamp(1, MAX_BAKE_CANVAS_DIM) as usize;
    let total = w * h;
    let s = (scale * 0.95).max(0.25);
    let inv_s = 1.0 / s;
    let nw = night_warmth.clamp(0.0, 1.0);

    let elev_rad = ELEV_DEG.to_radians();
    let sin_elev = elev_rad.sin();
    let cos_elev = elev_rad.cos();
    let ray_dir = Vec3::new(0.0, -sin_elev, -cos_elev);
    let view_dir = Vec3::new(0.0, sin_elev, cos_elev);
    let key_dir = Vec3::new(-0.42, 0.72, 0.55).normalize();
    let fill_dir = Vec3::new(0.65, 0.22, 0.42).normalize();
    let lamp_dir = Vec3::new(0.75, 0.35, 0.55).normalize();
    let half_key_view = (key_dir + view_dir).normalize();

    let z_split = get_front_split_z(skin, is_double);
    let (sh_rx, sh_rz, sh_strength) = match skin {
        CatBedSkin::WoodTent => (if is_double { 86.0 } else { 58.0 }, if is_double { 44.0 } else { 40.0 }, 0.30),
        CatBedSkin::FruitJelly => (if is_double { 82.0 } else { 54.0 }, if is_double { 44.0 } else { 39.0 }, 0.31),
        CatBedSkin::CatTree => (if is_double { 82.0 } else { 58.0 }, 41.0, 0.32),
        CatBedSkin::CloudCushion => (if is_double { 90.0 } else { 56.0 }, if is_double { 44.0 } else { 40.0 }, 0.29),
    };
    let (bound_c, bound_r) = get_bounds(skin, is_double);

    let ctx = BakeContext {
        skin,
        is_double,
        inv_s,
        cx: center_x,
        bottom_y,
        nw,
        sin_elev,
        cos_elev,
        ray_dir,
        view_dir,
        key_dir,
        fill_dir,
        lamp_dir,
        half_key_view,
        z_split,
        second_floor_y: CAT_TREE_SECOND_FLOOR_WORLD_Y,
        inv_sh_rx: 1.0 / sh_rx,
        inv_sh_rz: 1.0 / sh_rz,
        sh_strength,
        bound_c,
        bound_r,
    };

    let mut body = vec![[0.0_f32; 4]; total];
    let mut front = if build_front_layer {
        vec![[0.0_f32; 4]; total]
    } else {
        Vec::new()
    };
    let mut sh_a = vec![0.0_f32; total];

    let front_opt = if build_front_layer {
        Some(front.as_mut_slice())
    } else {
        None
    };
    bake_rows_parallel(&mut body, front_opt, &mut sh_a, w, h, &ctx);

    // Pure outer 3.65px die-cut white sticker border computed ONLY from BackLayer silhouette alpha.
    let outline_px = 3.65 * s;
    let max_search = outline_px + 1.5;
    let rad = (max_search.ceil() as i32).max(1);
    let outline_dist = compute_outer_distance_field(&body, w, h, rad);

    // Warm studio brown contact shadow + soft cream-white sticker outline.
    const SH_COL: [f32; 3] = [0.28, 0.20, 0.14];
    const OUT_COL: [f32; 3] = [0.996, 0.992, 0.985];
    let out_r = OUT_COL[0];
    let out_g = OUT_COL[1] - nw * 0.025;
    let out_b = OUT_COL[2] - nw * 0.06;

    let mut back_rgba = vec![0_u8; total * 4];
    for i in 0..total {
        let sa = sh_a[i].clamp(0.0, 1.0);
        let mut cr = SH_COL[0] * sa;
        let mut cg = SH_COL[1] * sa;
        let mut cb = SH_COL[2] * sa;
        let mut ca = sa;

        let [br_s, bg_s, bb_s, ba] = body[i];
        let dist = outline_dist[i];
        if ba < 0.999 && dist <= max_search {
            let oa = smoothstep(outline_px + 0.65, outline_px - 0.65, dist);
            let inv_oa = 1.0 - oa;
            cr = out_r * oa + cr * inv_oa;
            cg = out_g * oa + cg * inv_oa;
            cb = out_b * oa + cb * inv_oa;
            ca = oa + ca * inv_oa;
        }

        if ba > 0.001 {
            let inv_ba = 1.0 - ba;
            cr = br_s * ba + cr * inv_ba;
            cg = bg_s * ba + cg * inv_ba;
            cb = bb_s * ba + cb * inv_ba;
            ca = ba + ca * inv_ba;
        }

        let px = pack_premul(cr, cg, cb, ca);
        let o = i * 4;
        back_rgba[o..o + 4].copy_from_slice(&px);
    }

    let front_rgba = if build_front_layer {
        let mut buf = vec![0_u8; total * 4];
        for i in 0..total {
            let [fr_s, fg_s, fb_s, fa] = front[i];
            if fa > 0.002 {
                // Premultiplied output; NO hard white border along interior split edge!
                let px = pack_premul(fr_s * fa, fg_s * fa, fb_s * fa, fa);
                let o = i * 4;
                buf[o..o + 4].copy_from_slice(&px);
            }
        }
        buf
    } else {
        Vec::new()
    };

    let metrics = BedGeometryMetrics::from_canvas(
        skin,
        is_double,
        w as u32,
        h as u32,
        scale,
        center_x,
        bottom_y,
    );

    BakedCatBed {
        width: w as u32,
        height: h as u32,
        back_rgba,
        front_rgba,
        metrics,
    }
}

// =========================================================================
// Internal Baking Pipeline
// =========================================================================

#[derive(Clone, Copy)]
struct BakeContext {
    skin: CatBedSkin,
    is_double: bool,
    inv_s: f32,
    cx: f32,
    bottom_y: f32,
    nw: f32,
    sin_elev: f32,
    cos_elev: f32,
    ray_dir: Vec3,
    view_dir: Vec3,
    key_dir: Vec3,
    fill_dir: Vec3,
    lamp_dir: Vec3,
    half_key_view: Vec3,
    z_split: f32,
    second_floor_y: f32,
    inv_sh_rx: f32,
    inv_sh_rz: f32,
    sh_strength: f32,
    bound_c: Vec3,
    bound_r: f32,
}

fn bake_rows_parallel(
    body: &mut [[f32; 4]],
    front: Option<&mut [[f32; 4]]>,
    sh_a: &mut [f32],
    w: usize,
    h: usize,
    ctx: &BakeContext,
) {
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(2, 6);

    if h < 16 || workers <= 1 {
        let mut front_opt = front;
        raymarch_band(body, front_opt.as_deref_mut(), sh_a, w, 0, h, ctx);
        return;
    }

    let rows_per_chunk = (h + workers - 1) / workers;
    let elems_per_chunk = rows_per_chunk * w;

    std::thread::scope(|scope| {
        let body_chunks = body.chunks_mut(elems_per_chunk);
        let sh_chunks = sh_a.chunks_mut(elems_per_chunk);
        match front {
            Some(front_slice) => {
                let front_chunks = front_slice.chunks_mut(elems_per_chunk);
                for (chunk_idx, ((b_chunk, f_chunk), s_chunk)) in body_chunks
                    .zip(front_chunks)
                    .zip(sh_chunks)
                    .enumerate()
                {
                    let y_start = chunk_idx * rows_per_chunk;
                    let chunk_h = s_chunk.len() / w;
                    scope.spawn(move || {
                        raymarch_band(b_chunk, Some(f_chunk), s_chunk, w, y_start, chunk_h, ctx);
                    });
                }
            }
            None => {
                for (chunk_idx, (b_chunk, s_chunk)) in body_chunks.zip(sh_chunks).enumerate() {
                    let y_start = chunk_idx * rows_per_chunk;
                    let chunk_h = s_chunk.len() / w;
                    scope.spawn(move || {
                        raymarch_band(b_chunk, None, s_chunk, w, y_start, chunk_h, ctx);
                    });
                }
            }
        }
    });
}

fn raymarch_band(
    body: &mut [[f32; 4]],
    mut front: Option<&mut [[f32; 4]]>,
    sh_a: &mut [f32],
    w: usize,
    y_start: usize,
    chunk_h: usize,
    ctx: &BakeContext,
) {
    const SUB_OFFSETS: [f32; 2] = [-0.25, 0.25];
    let build_front = front.is_some();
    let bound_r2 = ctx.bound_r * ctx.bound_r;

    for local_y in 0..chunk_h {
        let py = (y_start + local_y) as f32;
        let row_off = local_y * w;
        for px in 0..w {
            let px_f = px as f32;
            let mut acc_r = 0.0_f32;
            let mut acc_g = 0.0_f32;
            let mut acc_b = 0.0_f32;
            let mut acc_a = 0.0_f32;
            let mut f_acc_r = 0.0_f32;
            let mut f_acc_g = 0.0_f32;
            let mut f_acc_b = 0.0_f32;
            let mut f_acc_a = 0.0_f32;
            let mut acc_sh = 0.0_f32;

            for &oy in &SUB_OFFSETS {
                let sub_y = py + oy;
                let sy_w = (ctx.bottom_y - sub_y) * ctx.inv_s;
                let ro_y = sy_w * ctx.cos_elev + ctx.view_dir.y * 155.0;
                let ro_z = -sy_w * ctx.sin_elev + ctx.view_dir.z * 155.0;

                // Plane intersection with y = 0 for soft ground contact shadow
                if ctx.ray_dir.y.abs() > 1e-4 {
                    let t_floor = -ro_y / ctx.ray_dir.y;
                    if t_floor > 0.0 {
                        let fz = ro_z + ctx.ray_dir.z * t_floor;
                        let sx_w_floor = (px_f - ctx.cx) * ctx.inv_s;
                        let fx = (sx_w_floor - 2.5) * ctx.inv_sh_rx;
                        let fzn = (fz + 3.0) * ctx.inv_sh_rz;
                        let fd = (fx * fx + fzn * fzn).sqrt();
                        if fd < 1.18 {
                            let sm = 1.0 - smoothstep(0.32, 1.16, fd);
                            acc_sh += sm * sm * ctx.sh_strength;
                        }
                    }
                }

                for &ox in &SUB_OFFSETS {
                    let sub_x = px_f + ox;
                    let sx_w = (sub_x - ctx.cx) * ctx.inv_s;
                    let ro = Vec3::new(sx_w, ro_y, ro_z);

                    // Ray-sphere early out
                    let oc = ro - ctx.bound_c;
                    let b_dot = oc.dot(ctx.ray_dir);
                    let c_val = oc.dot(oc) - bound_r2;
                    let disc = b_dot * b_dot - c_val;
                    if disc < 0.0 {
                        continue;
                    }
                    let sqrt_disc = disc.sqrt();
                    let mut t = (-b_dot - sqrt_disc).max(0.0);
                    let t_max = -b_dot + sqrt_disc + 2.0;

                    let mut hit = false;
                    let mut mat_id = 0_u8;
                    let mut hit_pos = Vec3::ZERO;
                    for _ in 0..68 {
                        let pos = ro + ctx.ray_dir * t;
                        let (d, m) = map_bed(ctx.skin, ctx.is_double, pos);
                        if d < 0.08 {
                            hit = true;
                            mat_id = m;
                            hit_pos = pos;
                            break;
                        }
                        t += d * 0.92;
                        if t > t_max {
                            break;
                        }
                    }

                    if !hit {
                        continue;
                    }

                    let n = calc_normal(ctx.skin, ctx.is_double, hit_pos);
                    let (sr, sg, sb) = shade_bed_pixel(ctx, hit_pos, n, mat_id);

                    acc_r += sr;
                    acc_g += sg;
                    acc_b += sb;
                    acc_a += 1.0;

                    // Strictly exclude MAT_INNER_CUSHION so inner mat never covers cat paws!
                    if build_front && mat_id != MAT_INNER_CUSHION && hit_pos.z > ctx.z_split - 1.0 {
                        let z_fade = compute_front_alpha_mask(
                            ctx.skin,
                            hit_pos,
                            ctx.z_split,
                            ctx.second_floor_y,
                        );
                        if z_fade > 0.005 {
                            f_acc_r += sr * z_fade;
                            f_acc_g += sg * z_fade;
                            f_acc_b += sb * z_fade;
                            f_acc_a += z_fade;
                        }
                    }
                }
            }

            let idx = row_off + px;
            sh_a[idx] = acc_sh * 0.5;
            if acc_a > 0.0 {
                let inv_a = 1.0 / acc_a;
                body[idx] = [acc_r * inv_a, acc_g * inv_a, acc_b * inv_a, acc_a * 0.25];
            }
            if let Some(ref mut f_buf) = front {
                if f_acc_a > 0.0 {
                    let inv_fa = 1.0 / f_acc_a;
                    f_buf[idx] = [
                        f_acc_r * inv_fa,
                        f_acc_g * inv_fa,
                        f_acc_b * inv_fa,
                        f_acc_a * 0.25,
                    ];
                }
            }
        }
    }
}

/// Fast exact Euclidean distance outside the silhouette alpha mask (bounded radius ~ 4-8px).
fn compute_outer_distance_field(body: &[[f32; 4]], w: usize, h: usize, rad: i32) -> Vec<f32> {
    let mut out_dist = vec![0.0_f32; w * h];
    let big = rad as f32 + 4.0;
    let side = (rad * 2 + 1) as usize;
    let mut offsets: Vec<(i32, i32, f32)> = Vec::with_capacity(side * side);
    let max_kernel_d = rad as f32 + 0.5;
    for dy in -rad..=rad {
        for dx in -rad..=rad {
            if dx == 0 && dy == 0 {
                continue;
            }
            let d = ((dx * dx + dy * dy) as f32).sqrt();
            if d <= max_kernel_d {
                offsets.push((dx, dy, d));
            }
        }
    }

    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(2, 6);

    if h < 16 || workers <= 1 {
        outer_dist_band(body, &mut out_dist, w, h, 0, h, big, &offsets);
        return out_dist;
    }

    let rows_per_chunk = (h + workers - 1) / workers;
    let elems_per_chunk = rows_per_chunk * w;
    let offsets_ref = &offsets;

    std::thread::scope(|scope| {
        for (chunk_idx, dist_chunk) in out_dist.chunks_mut(elems_per_chunk).enumerate() {
            let y_start = chunk_idx * rows_per_chunk;
            let chunk_h = dist_chunk.len() / w;
            scope.spawn(move || {
                outer_dist_band(body, dist_chunk, w, h, y_start, chunk_h, big, offsets_ref);
            });
        }
    });

    out_dist
}

#[allow(clippy::too_many_arguments)]
fn outer_dist_band(
    body: &[[f32; 4]],
    out_dist: &mut [f32],
    w: usize,
    h: usize,
    y_start: usize,
    chunk_h: usize,
    big: f32,
    offsets: &[(i32, i32, f32)],
) {
    let w_i32 = w as i32;
    let h_i32 = h as i32;
    for local_y in 0..chunk_h {
        let y = y_start + local_y;
        let y_i32 = y as i32;
        let global_row = y * w;
        let local_row = local_y * w;
        for x in 0..w {
            if body[global_row + x][3] >= 0.48 {
                out_dist[local_row + x] = 0.0;
                continue;
            }
            let x_i32 = x as i32;
            let mut best = big;
            for &(dx, dy, d) in offsets {
                if d >= best {
                    continue;
                }
                let nx = x_i32 + dx;
                let ny = y_i32 + dy;
                if nx < 0 || ny < 0 || nx >= w_i32 || ny >= h_i32 {
                    continue;
                }
                let na = body[ny as usize * w + nx as usize][3];
                if na > 0.15 {
                    let adj = d - ((na - 0.15) / 0.85).clamp(0.0, 0.85) * 0.65;
                    if adj < best {
                        best = adj;
                    }
                }
            }
            out_dist[local_row + x] = best.max(0.0);
        }
    }
}

#[inline]
fn pack_premul(pr: f32, pg: f32, pb: f32, a: f32) -> [u8; 4] {
    if a <= 0.001 {
        return [0, 0, 0, 0];
    }
    let ac = a.clamp(0.0, 1.0);
    let ia = (ac * 255.0 + 0.5) as u8;
    let ir = ((pr.clamp(0.0, ac) * 255.0 + 0.5) as u8).min(ia);
    let ig = ((pg.clamp(0.0, ac) * 255.0 + 0.5) as u8).min(ia);
    let ib = ((pb.clamp(0.0, ac) * 255.0 + 0.5) as u8).min(ia);
    [ir, ig, ib, ia]
}

fn project_seat_to_canvas(
    world_seat: Vec3,
    center_x: f32,
    bottom_y: f32,
    scale: f32,
    bake_scale: f32,
) -> (Vec2, Vec2) {
    let elev_rad = ELEV_DEG.to_radians();
    let sin_elev = elev_rad.sin();
    let cos_elev = elev_rad.cos();
    let proj_y = (world_seat.y * cos_elev - world_seat.z * sin_elev) * bake_scale;
    let foot_x = center_x + world_seat.x * bake_scale;
    let foot_y = bottom_y - proj_y;
    let center_y = foot_y - CAT_FOOT_PLANE_OFFSET * scale.clamp(SCALE_MIN, SCALE_MAX);
    (Vec2::new(foot_x, center_y), Vec2::new(foot_x, foot_y))
}

#[inline]
fn get_bed_width(skin: CatBedSkin, is_double: bool, s: f32) -> f32 {
    let base = match skin {
        CatBedSkin::WoodTent => if is_double { 186.0 } else { 124.0 },
        CatBedSkin::FruitJelly => if is_double { 182.0 } else { 120.0 },
        CatBedSkin::CatTree => if is_double { 180.0 } else { 124.0 },
        CatBedSkin::CloudCushion => if is_double { 196.0 } else { 126.0 },
    };
    base * s
}

#[inline]
fn get_bed_body_height(skin: CatBedSkin, is_double: bool, s: f32) -> f32 {
    let base = match skin {
        CatBedSkin::WoodTent => if is_double { 132.0 } else { 124.0 },
        CatBedSkin::FruitJelly => if is_double { 116.0 } else { 106.0 },
        CatBedSkin::CatTree => 150.0,
        CatBedSkin::CloudCushion => if is_double { 68.0 } else { 62.0 },
    };
    base * s
}

#[inline]
const fn get_front_lip_world_y(skin: CatBedSkin) -> f32 {
    match skin {
        CatBedSkin::CloudCushion => 25.6,
        CatBedSkin::WoodTent => 32.0,
        CatBedSkin::FruitJelly => 28.0,
        // 1F cave front lip occlusion height (2F perch stays unoccluded above y = 86).
        CatBedSkin::CatTree => 46.0,
    }
}

#[inline]
const fn get_bounds(skin: CatBedSkin, is_double: bool) -> (Vec3, f32) {
    match skin {
        CatBedSkin::WoodTent => (
            Vec3::new(0.0, if is_double { 54.0 } else { 50.0 }, 0.0),
            if is_double { 116.0 } else { 84.0 },
        ),
        CatBedSkin::FruitJelly => (
            Vec3::new(0.0, if is_double { 40.0 } else { 36.0 }, 0.0),
            if is_double { 114.0 } else { 82.0 },
        ),
        CatBedSkin::CatTree => (
            Vec3::new(0.0, 68.0, 0.0),
            if is_double { 126.0 } else { 112.0 },
        ),
        CatBedSkin::CloudCushion => (
            Vec3::new(0.0, 18.0, 0.0),
            if is_double { 114.0 } else { 74.0 },
        ),
    }
}

#[inline]
const fn get_front_split_z(skin: CatBedSkin, is_double: bool) -> f32 {
    match skin {
        CatBedSkin::WoodTent => 20.0,
        CatBedSkin::FruitJelly => if is_double { 18.0 } else { 16.0 },
        CatBedSkin::CatTree => 15.0,
        CatBedSkin::CloudCushion => if is_double { 17.0 } else { 15.0 },
    }
}

/// Crisp pure 3D geometry Z-depth split (2 world-unit AA edge, zero vertical fog bands).
/// `CatTree` additionally clips strictly below the 2F lookout floor bottom face.
#[inline]
fn compute_front_alpha_mask(
    skin: CatBedSkin,
    p: Vec3,
    z_split: f32,
    second_floor_y: f32,
) -> f32 {
    let z_mask = smoothstep(z_split - 1.0, z_split + 1.0, p.z);
    if skin == CatBedSkin::CatTree {
        let y_mask = smoothstep(second_floor_y + 0.8, second_floor_y - 1.2, p.y);
        z_mask * y_mask
    } else {
        z_mask
    }
}

// =========================================================================
// 4 Sculpted 3D Blind-Box Cat Beds (100% pure SDF primitives)
// =========================================================================

#[inline]
fn map_bed(skin: CatBedSkin, is_double: bool, p: Vec3) -> (f32, u8) {
    match skin {
        CatBedSkin::WoodTent => map_wood_tent(is_double, p),
        CatBedSkin::FruitJelly => map_fruit_jelly(is_double, p),
        CatBedSkin::CatTree => map_cat_tree(is_double, p),
        CatBedSkin::CloudCushion => map_cloud_cushion(is_double, p),
    }
}

#[inline]
fn map_bed_only(skin: CatBedSkin, is_double: bool, p: Vec3) -> f32 {
    map_bed(skin, is_double, p).0
}

/// 0. ☁️ 奶油甜甜圈云朵窝 (`CloudCushion`).
fn map_cloud_cushion(is_double: bool, p: Vec3) -> (f32, u8) {
    let rx = if is_double { 76.0 } else { 40.0 };
    let rz = if is_double { 31.0 } else { 27.0 };
    let tube_r = if is_double { 12.0 } else { 11.8 };
    let ring_y = 12.6;

    let qx = p.x / rx;
    let qz = p.z / rz;
    let q_len2 = qx * qx + qz * qz;
    let ell_len = q_len2.sqrt();
    let approx_ring_dist = if ell_len < 1e-4 {
        -rx.min(rz)
    } else {
        (ell_len - 1.0)
            * ((rx * rx * qx * qx + rz * rz * qz * qz) / q_len2.max(1e-5)).sqrt()
    };
    let dy_ring = p.y - ring_y;
    let d_ring = (approx_ring_dist * approx_ring_dist + dy_ring * dy_ring).sqrt() - tube_r;

    // Smoothly blend plump cream cloud puffs around the perimeter (10 single / 14 double).
    let lobes = if is_double { 14 } else { 10 };
    let mut d_lobes = 1e5_f32;
    for i in 0..lobes {
        let ang = (i as f32 / lobes as f32) * TAU;
        let lx = ang.cos() * rx;
        let lz = ang.sin() * rz;
        let back_boost = (-lz / rz).clamp(0.0, 1.0) * 3.4;
        let even = (i & 1) == 0;
        let puff_r = if even { 13.0 } else { 11.6 } + back_boost * 0.45;
        let ly = ring_y + if even { 1.4 } else { -0.5 } + back_boost * 0.65;
        let d_l = sd_sphere(p, Vec3::new(lx, ly, lz), puff_r);
        d_lobes = if i == 0 { d_l } else { smin(d_lobes, d_l, 5.2) };
    }

    let d_outer = smin(d_ring, d_lobes, 4.6);
    let d_cushion = sd_ellipsoid(p.x, (p.y - 6.2) * 1.48, p.z, rx * 0.92, 9.2, rz * 0.90);
    let d_total = smax(smin(d_outer, d_cushion, 3.2), -p.y, 2.2);
    let mat_id = if d_cushion < d_outer + 1.8 {
        MAT_INNER_CUSHION
    } else {
        MAT_BASE
    };
    (d_total, mat_id)
}

/// 1. ⛺ 奶油毛绒圆顶小猫屋 (`WoodTent`).
fn map_wood_tent(is_double: bool, p: Vec3) -> (f32, u8) {
    let rx = if is_double { 80.0 } else { 48.0 };
    let ry = if is_double { 54.0 } else { 50.0 };
    let rz = if is_double { 42.0 } else { 40.0 };
    let dome_cy = if is_double { 44.0 } else { 40.0 };
    let dome_squash_y = if is_double { 0.88 } else { 0.90 };

    let d_dome = sd_ellipsoid(p.x, (p.y - dome_cy) * dome_squash_y, p.z, rx, ry, rz);
    let base_half_h = if is_double { 28.0 } else { 26.0 };
    let d_base = sd_round_box(
        p - Vec3::new(0.0, base_half_h, -1.0),
        Vec3::new(rx - 3.0, base_half_h, rz - 4.0),
        16.0,
    );
    let d_body = smax(smin(d_dome, d_base, 9.5), -p.y, 2.6);

    let door_half_w = if is_double { 58.0 } else { 30.0 };
    let door_top_y = if is_double { 80.0 } else { 77.0 };
    let arch_rise = if is_double { 22.0 } else { 19.0 };
    let d_door = sd_wide_arch_cutout(p, 0.0, 5.0, door_top_y, 20.0, door_half_w, arch_rise, 34.0);
    let d_shell = smax(d_body, -d_door, 3.6);

    // Cozy thick plush mat resting inside the cave (front edge at Z = +18, strictly behind z_split = 20).
    let d_mat = sd_round_box(
        p - Vec3::new(0.0, 4.5, -2.0),
        Vec3::new(if is_double { 60.0 } else { 32.0 }, 4.5, 20.0),
        3.6,
    );
    let mut d_all = smin(d_shell, d_mat, 2.0);
    let mut mat_id = if d_mat < d_shell + 0.6 {
        MAT_INNER_CUSHION
    } else {
        MAT_BASE
    };

    let crown_y = dome_cy + ry / dome_squash_y;
    let d_knob_base = sd_ellipsoid(p.x, p.y - (crown_y - 1.5), p.z + 1.0, 10.5, 4.8, 9.5);
    let d_pom = sd_sphere(p, Vec3::new(0.0, crown_y + 4.2, -1.0), 7.4);
    if d_knob_base < d_all {
        d_all = d_knob_base;
        mat_id = MAT_WOOD;
    }
    if d_pom < d_all {
        d_all = d_pom;
        mat_id = MAT_POM;
    }

    (d_all, mat_id)
}

/// 2. 🍊 3D 胖橘子窝 (`FruitJelly`).
fn map_fruit_jelly(is_double: bool, p: Vec3) -> (f32, u8) {
    let rx = if is_double { 78.0 } else { 46.0 };
    let ry = if is_double { 42.0 } else { 38.0 };
    let rz = if is_double { 41.0 } else { 37.0 };
    let cy = if is_double { 34.0 } else { 32.0 };

    let mut d_orange = sd_ellipsoid(p.x, p.y - cy, p.z, rx, ry, rz);
    d_orange = smax(d_orange, -p.y, 2.8);
    let d_dimple = sd_sphere(p, Vec3::new(0.0, cy + ry + 3.2, -3.0), 11.0);
    d_orange = smax(d_orange, -d_dimple, 3.0);

    let open_rx = if is_double { 57.0 } else { 32.0 };
    let open_ry = if is_double { 29.0 } else { 26.0 };
    let open_rz = if is_double { 35.0 } else { 31.0 };
    let q = p - Vec3::new(0.0, if is_double { 42.0 } else { 39.0 }, 16.0);
    // Tilt ~18 deg upward-forward
    let c = 0.95106_f32;
    let sn = 0.30902_f32;
    let qy = q.y * c - q.z * sn;
    let qz = q.y * sn + q.z * c;
    let d_cavity = sd_ellipsoid(q.x, qy, qz, open_rx, open_ry, open_rz);

    let d_shell = smax(d_orange, -d_cavity, 4.0);
    let d_cushion = sd_ellipsoid(p.x, (p.y - 9.0) * 1.45, p.z, open_rx * 0.96, 8.8, 20.0);
    let mut d_all = smin(d_shell, d_cushion, 2.4);

    let near_cavity = d_cavity < 2.4 && p.y > 9.0;
    let mut mat_id = if d_cushion < d_shell + 0.9 {
        MAT_INNER_CUSHION
    } else if near_cavity {
        MAT_PEEL_INNER
    } else {
        MAT_BASE
    };

    let stem_base_y = cy + ry - 4.5;
    let d_stem_a = sd_capsule(
        p,
        Vec3::new(0.0, stem_base_y, -3.0),
        Vec3::new(2.8, stem_base_y + 12.0, -4.0),
        2.5,
    );
    let d_stem_b = sd_capsule(
        p,
        Vec3::new(2.8, stem_base_y + 12.0, -4.0),
        Vec3::new(6.8, stem_base_y + 14.5, -4.0),
        2.1,
    );
    let d_stem = smin(d_stem_a, d_stem_b, 1.6);
    if d_stem < d_all {
        d_all = d_stem;
        mat_id = MAT_STEM;
    }

    let d_leaf_l = sd_leaf_3d(
        p - Vec3::new(-1.5, stem_base_y + 4.5, -3.0),
        -0.45,
        0.25,
        16.0,
        6.8,
        2.4,
    );
    let d_leaf_r = sd_leaf_3d(
        p - Vec3::new(2.5, stem_base_y + 5.2, -2.5),
        2.55,
        -0.22,
        13.5,
        5.8,
        2.2,
    );
    let d_leaves = d_leaf_l.min(d_leaf_r);
    if d_leaves < d_all {
        d_all = d_leaves;
        mat_id = MAT_LEAF;
    }

    (d_all, mat_id)
}

/// 3. 🌳 奶油原木双层猫爬架 (`CatTree`).
fn map_cat_tree(is_double: bool, p: Vec3) -> (f32, u8) {
    let base_rx = if is_double { 68.0 } else { 46.0 };
    let mut d_all = smax(
        sd_round_box(p - Vec3::new(0.0, 5.5, 0.0), Vec3::new(base_rx, 5.5, 30.0), 4.6),
        -p.y,
        1.8,
    );
    let mut mat_id = MAT_WOOD;

    // 1F cozy rounded cream plush cave barrel.
    let cave_cx = if is_double { -28.0 } else { 0.0 };
    let cave_rx = if is_double { 36.0 } else { 34.0 };
    let d_cave_outer = sd_round_box(
        p - Vec3::new(cave_cx, 45.5, -2.0),
        Vec3::new(cave_rx, 38.5, 24.0),
        11.0,
    );
    let d_cave_arch = sd_wide_arch_cutout(p, cave_cx, 7.0, 77.0, 18.0, 27.0, 17.0, 30.0);
    let d_cave = smax(d_cave_outer, -d_cave_arch, 3.2);
    // Soft cushion pad inside 1F cave (front edge at Z = +14, strictly behind z_split = 15).
    let d_cave_pad = sd_round_box(
        p - Vec3::new(cave_cx, 9.6, -2.0),
        Vec3::new(cave_rx - 6.0, 2.8, 16.0),
        2.0,
    );
    if d_cave < d_all {
        d_all = d_cave;
        mat_id = MAT_BASE;
    }
    if d_cave_pad < d_all {
        d_all = d_cave_pad;
        mat_id = MAT_INNER_CUSHION;
    }

    // Sisal scratching post(s).
    let perch_cx = if is_double { 28.0 } else { 0.0 };
    let perch_y = 92.0;
    let d_posts = if is_double {
        let main = sd_capsule(
            p,
            Vec3::new(perch_cx + 10.0, 9.0, -4.0),
            Vec3::new(perch_cx + 10.0, perch_y - 4.0, -4.0),
            8.6,
        );
        let support = sd_capsule(
            p,
            Vec3::new(12.0, 9.0, -12.0),
            Vec3::new(12.0, perch_y - 6.0, -12.0),
            5.2,
        );
        main.min(support)
    } else {
        let p_l = sd_capsule(
            p,
            Vec3::new(-32.0, 9.0, -10.0),
            Vec3::new(-32.0, perch_y - 4.0, -10.0),
            6.2,
        );
        let p_r = sd_capsule(
            p,
            Vec3::new(32.0, 9.0, -10.0),
            Vec3::new(32.0, perch_y - 4.0, -10.0),
            6.2,
        );
        p_l.min(p_r)
    };
    if d_posts < d_all {
        d_all = d_posts;
        mat_id = MAT_SISAL;
    }

    // 2F creamy donut lookout platform.
    let dish_rx = if is_double { 36.0 } else { 38.0 };
    let dish_rz = 26.0;
    let d_deck = sd_ellipsoid(p.x - perch_cx, (p.y - perch_y) * 1.55, p.z, dish_rx, 8.6, dish_rz);

    let rim_rx = dish_rx - 3.5;
    let rim_rz = dish_rz - 2.5;
    let qx = (p.x - perch_cx) / rim_rx;
    let qz = p.z / rim_rz;
    let q_len2 = qx * qx + qz * qz;
    let ell_len = q_len2.sqrt();
    let approx_ring = if ell_len < 1e-4 {
        -rim_rz
    } else {
        (ell_len - 1.0)
            * ((rim_rx * rim_rx * qx * qx + rim_rz * rim_rz * qz * qz) / q_len2.max(1e-5)).sqrt()
    };
    let front_dip = (p.z / dish_rz).clamp(0.0, 1.0) * 2.5;
    let dy_rim = p.y - (perch_y + 5.6 - front_dip);
    let d_torus_rim = (approx_ring * approx_ring + dy_rim * dy_rim).sqrt() - 6.8;

    let mut d_perch = smin(d_deck, d_torus_rim, 5.2);
    let d_perch_pad = sd_ellipsoid(
        p.x - perch_cx,
        (p.y - (perch_y + 4.4)) * 1.9,
        p.z,
        dish_rx - 7.5,
        4.2,
        dish_rz - 6.0,
    );
    d_perch = smin(d_perch, d_perch_pad, 2.2);
    if d_perch < d_all {
        d_all = d_perch;
        mat_id = if d_perch_pad < d_deck + 1.4 && p.y > perch_y + 2.0 {
            MAT_INNER_CUSHION
        } else {
            MAT_BASE
        };
    }

    // Dangling plush pom-pom toy kept off the 1F doorway sightline.
    let pom_x = if is_double { 14.0 } else { 31.0 };
    let d_cord = sd_capsule(
        p,
        Vec3::new(pom_x, perch_y - 5.0, 10.0),
        Vec3::new(pom_x, perch_y - 20.0, 10.0),
        1.1,
    );
    let d_pom = sd_sphere(p, Vec3::new(pom_x, perch_y - 24.0, 10.0), 5.6);
    if d_cord < d_all {
        d_all = d_cord;
        mat_id = MAT_WOOD;
    }
    if d_pom < d_all {
        d_all = d_pom;
        mat_id = MAT_POM;
    }

    (d_all, mat_id)
}

// =========================================================================
// Shading (Matches CatSdfRenderer.cs 3-point soft studio + multi-step AO)
// =========================================================================

fn shade_bed_pixel(ctx: &BakeContext, p: Vec3, n: Vec3, mat_id: u8) -> (f32, f32, f32) {
    let mut cr: f32;
    let mut cg: f32;
    let mut cb: f32;
    let mut spec_str = 0.035_f32;
    let mut rim_str = 0.22_f32;
    let diff_boost = 0.30_f32;

    match ctx.skin {
        CatBedSkin::WoodTent => {
            if mat_id == MAT_INNER_CUSHION {
                cr = 0.85;
                cg = 0.72;
                cb = 0.58;
            } else if mat_id == MAT_WOOD {
                cr = 0.70;
                cg = 0.51;
                cb = 0.34;
                spec_str = 0.08;
            } else if mat_id == MAT_POM {
                cr = 0.96;
                cg = 0.84;
                cb = 0.73;
            } else {
                let cave_inner = smoothstep(18.0, -2.0, p.z)
                    * smoothstep(76.0, 16.0, p.y)
                    * smoothstep(
                        if ctx.is_double { 60.0 } else { 32.0 },
                        if ctx.is_double { 42.0 } else { 18.0 },
                        p.x.abs(),
                    );
                let ht = (p.y / 96.0).clamp(0.0, 1.0);
                cr = 0.92 + 0.06 * ht;
                cg = 0.84 + 0.09 * ht;
                cb = 0.73 + 0.14 * ht;
                let grain = (p.x * 0.9 + p.y * 0.4).sin() * (p.z * 0.8).cos() * 0.015;
                cr += grain;
                cg += grain * 0.9;
                cb += grain * 0.8;
                cr += (0.58 - cr) * cave_inner * 0.65;
                cg += (0.43 - cg) * cave_inner * 0.65;
                cb += (0.31 - cb) * cave_inner * 0.65;
            }
        }
        CatBedSkin::FruitJelly => {
            if mat_id == MAT_INNER_CUSHION {
                cr = 0.91;
                cg = 0.79;
                cb = 0.64;
            } else if mat_id == MAT_PEEL_INNER {
                cr = 0.99;
                cg = 0.90;
                cb = 0.73;
            } else if mat_id == MAT_LEAF {
                cr = 0.37;
                cg = 0.70;
                cb = 0.28;
                spec_str = 0.12;
            } else if mat_id == MAT_STEM {
                cr = 0.46;
                cg = 0.29;
                cb = 0.16;
                spec_str = 0.06;
            } else {
                let ht = (p.y / 62.0).clamp(0.0, 1.0);
                cr = 0.95 + 0.05 * ht;
                cg = 0.47 + 0.19 * ht;
                cb = 0.11 + 0.08 * ht;
                let dimple = (p.x * 1.15).sin() * (p.y * 1.15).sin() * (p.z * 1.15).cos();
                let d_mul = dimple * 0.032;
                cr += d_mul;
                cg += d_mul * 0.7;
                spec_str = 0.20;
                rim_str = 0.26;
            }
        }
        CatBedSkin::CatTree => {
            if mat_id == MAT_WOOD {
                let grain = (p.z * 0.55 + (p.x * 0.18).sin() * 2.2).sin() * 0.048;
                cr = 0.78 + grain;
                cg = 0.59 + grain * 0.8;
                cb = 0.41 + grain * 0.6;
                spec_str = 0.09;
            } else if mat_id == MAT_SISAL {
                let twist = (p.y * 1.65 + p.z.atan2(p.x) * 1.2).sin();
                let ridge = smoothstep(-0.35, 0.45, twist);
                cr = 0.72 + ridge * 0.16;
                cg = 0.60 + ridge * 0.16;
                cb = 0.43 + ridge * 0.14;
                spec_str = 0.02;
            } else if mat_id == MAT_INNER_CUSHION {
                cr = 0.86;
                cg = 0.74;
                cb = 0.61;
            } else if mat_id == MAT_POM {
                cr = 0.96;
                cg = 0.80;
                cb = 0.70;
            } else {
                let cave_cx = if ctx.is_double { -28.0 } else { 0.0 };
                let cave_inner = smoothstep(14.0, -4.0, p.z)
                    * smoothstep(72.0, 16.0, p.y)
                    * smoothstep(28.0, 14.0, (p.x - cave_cx).abs());
                let ht = (p.y / 96.0).clamp(0.0, 1.0);
                cr = 0.93 + 0.05 * ht;
                cg = 0.87 + 0.07 * ht;
                cb = 0.79 + 0.09 * ht;
                cr += (0.56 - cr) * cave_inner * 0.62;
                cg += (0.43 - cg) * cave_inner * 0.62;
                cb += (0.33 - cb) * cave_inner * 0.62;
            }
        }
        CatBedSkin::CloudCushion => {
            if mat_id == MAT_INNER_CUSHION {
                cr = 0.87;
                cg = 0.74;
                cb = 0.59;
            } else {
                let ht = ((p.y - 2.0) / 26.0).clamp(0.0, 1.0);
                cr = 0.93 + 0.055 * ht;
                cg = 0.85 + 0.095 * ht;
                cb = 0.75 + 0.135 * ht;
            }
        }
    }

    // Multi-step 3D ambient occlusion for deep plush recesses.
    let ao1 = (map_bed_only(ctx.skin, ctx.is_double, p + n * 2.0) / 2.0).clamp(0.18, 1.0);
    let ao2 = (map_bed_only(ctx.skin, ctx.is_double, p + n * 5.0) / 5.0).clamp(0.16, 1.0);
    let ao3 = (map_bed_only(ctx.skin, ctx.is_double, p + n * 10.5) / 10.5).clamp(0.20, 1.0);
    let ao4 = (map_bed_only(ctx.skin, ctx.is_double, p + n * 18.0) / 18.0).clamp(0.26, 1.0);
    let ground_ao = smoothstep(-1.0, 9.0, p.y) * 0.16 + 0.84;
    let ao = (0.22 + 0.78 * (ao1 * 0.30 + ao2 * 0.30 + ao3 * 0.24 + ao4 * 0.16)) * ground_ao;

    // Soft 3-point velvet studio lighting.
    let ndl_wrap = ((n.dot(ctx.key_dir) + 0.26) / 1.26).clamp(0.0, 1.0);
    let ndl_fill = n.dot(ctx.fill_dir).clamp(0.0, 1.0) * 0.14;
    let hemi = 0.5 + 0.5 * n.y;
    let ndv = n.dot(ctx.view_dir).clamp(0.0, 1.0);
    let fresnel = (1.0 - ndv).powf(2.4);

    let shade = (0.58 + ndl_wrap * (diff_boost + 0.08) + ndl_fill + hemi * 0.14) * ao;
    let mut r = cr * shade + fresnel * rim_str * 0.78;
    let mut g = cg * shade + 0.96 * fresnel * rim_str * 0.74;
    let mut b = cb * shade + 0.90 * fresnel * rim_str * 0.68;

    if spec_str > 0.01 {
        let spec = n.dot(ctx.half_key_view).clamp(0.0, 1.0).powf(26.0) * spec_str * ao;
        r += spec;
        g += 0.98 * spec;
        b += 0.94 * spec;
    }

    if ctx.nw > 0.001 {
        let lamp_ndl = n.dot(ctx.lamp_dir).clamp(0.0, 1.0);
        let lamp_rim = (1.0 - ndv).powf(2.2) * (0.28 + 0.72 * lamp_ndl);
        let tint_w = ctx.nw * 0.24;
        let rim_w = lamp_rim * 0.36 * ctx.nw;
        r += (r * 1.03 - r) * tint_w + rim_w;
        g += (g * 0.96 - g) * tint_w + 0.74 * rim_w;
        b += (b * 0.86 - b) * tint_w + 0.42 * rim_w;

        // WoodTent cave interior glows softly warm amber at night.
        if ctx.skin == CatBedSkin::WoodTent {
            let inside_cave = smoothstep(24.0, 0.0, p.z) * smoothstep(78.0, 10.0, p.y);
            let dx = p.x.abs() / if ctx.is_double { 60.0 } else { 32.0 };
            let radial = smoothstep(1.22, 0.15, dx);
            let glow = inside_cave * radial * ctx.nw * 0.72;
            r += (1.0 - r) * glow;
            g += (0.68 - g) * glow;
            b += (0.28 - b) * glow;
        }
    }

    (r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0))
}

#[inline]
fn calc_normal(skin: CatBedSkin, is_double: bool, p: Vec3) -> Vec3 {
    const E: f32 = 0.28;
    let dx = map_bed_only(skin, is_double, Vec3::new(p.x + E, p.y, p.z))
        - map_bed_only(skin, is_double, Vec3::new(p.x - E, p.y, p.z));
    let dy = map_bed_only(skin, is_double, Vec3::new(p.x, p.y + E, p.z))
        - map_bed_only(skin, is_double, Vec3::new(p.x, p.y - E, p.z));
    let dz = map_bed_only(skin, is_double, Vec3::new(p.x, p.y, p.z + E))
        - map_bed_only(skin, is_double, Vec3::new(p.x, p.y, p.z - E));
    let v = Vec3::new(dx, dy, dz);
    let len = v.length();
    if len > 1e-5 {
        v * (1.0 / len)
    } else {
        Vec3::Y
    }
}

// =========================================================================
// SDF Math Primitives
// =========================================================================

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let denom = e1 - e0;
    if denom.abs() < 1e-6 {
        return if x >= e1 { 1.0 } else { 0.0 };
    }
    let t = ((x - e0) / denom).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
    b + (a - b) * h - k * h * (1.0 - h)
}

#[inline]
fn smax(a: f32, b: f32, k: f32) -> f32 {
    -smin(-a, -b, k)
}

#[inline]
fn sd_sphere(p: Vec3, c: Vec3, r: f32) -> f32 {
    (p - c).length() - r
}

#[inline]
fn sd_ellipsoid(lx: f32, ly: f32, lz: f32, rx: f32, ry: f32, rz: f32) -> f32 {
    let k0x = lx / rx;
    let k0y = ly / ry;
    let k0z = lz / rz;
    let k0 = (k0x * k0x + k0y * k0y + k0z * k0z).sqrt();
    if k0 < 1e-5 {
        return -rx.min(ry.min(rz));
    }
    let k1x = lx / (rx * rx);
    let k1y = ly / (ry * ry);
    let k1z = lz / (rz * rz);
    let k1 = (k1x * k1x + k1y * k1y + k1z * k1z).sqrt();
    k0 * (k0 - 1.0) / k1
}

#[inline]
fn sd_round_box(p: Vec3, b: Vec3, r: f32) -> f32 {
    let qx = p.x.abs() - (b.x - r);
    let qy = p.y.abs() - (b.y - r);
    let qz = p.z.abs() - (b.z - r);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    let oz = qz.max(0.0);
    let out_d = (ox * ox + oy * oy + oz * oz).sqrt();
    let in_d = qx.max(qy.max(qz)).min(0.0);
    out_d + in_d - r
}

#[inline]
fn sd_capsule(p: Vec3, a: Vec3, b: Vec3, r: f32) -> f32 {
    let ba = b - a;
    let l2 = ba.dot(ba);
    if l2 < 1e-5 {
        return sd_sphere(p, a, r);
    }
    let pa = p - a;
    let h = (pa.dot(ba) / l2).clamp(0.0, 1.0);
    (pa - ba * h).length() - r
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn sd_wide_arch_cutout(
    p: Vec3,
    cx: f32,
    bottom_y: f32,
    top_y: f32,
    cz: f32,
    half_w: f32,
    arch_rise: f32,
    depth: f32,
) -> f32 {
    let dx = (p.x - cx).abs();
    let dz = (p.z - cz).abs();
    let spring_y = top_y - arch_rise;
    let d_2d = if p.y > spring_y && arch_rise > 0.5 {
        let safe_w = half_w.max(1.0);
        let ex = dx / safe_w;
        let ey = (p.y - spring_y) / arch_rise;
        let k0 = (ex * ex + ey * ey).sqrt();
        if k0 < 1e-5 {
            -half_w.min(arch_rise)
        } else {
            let kx = dx / (half_w * half_w);
            let ky = (p.y - spring_y) / (arch_rise * arch_rise);
            let k1 = (kx * kx + ky * ky).sqrt();
            k0 * (k0 - 1.0) / k1
        }
    } else {
        let mid_y = (bottom_y + spring_y) * 0.5;
        let half_h = (spring_y - bottom_y) * 0.5;
        let qx = dx - half_w;
        let qy = (p.y - mid_y).abs() - half_h;
        let ox = qx.max(0.0);
        let oy = qy.max(0.0);
        (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0)
    };
    let qz = dz - depth;
    let o_a = d_2d.max(0.0);
    let o_z = qz.max(0.0);
    (o_a * o_a + o_z * o_z).sqrt() + d_2d.max(qz).min(0.0)
}

#[inline]
fn sd_leaf_3d(p: Vec3, yaw: f32, pitch: f32, len: f32, wid: f32, thick: f32) -> f32 {
    let (sy, cy) = yaw.sin_cos();
    let x1 = p.x * cy - p.z * sy;
    let z1 = p.x * sy + p.z * cy;
    let y1 = p.y;
    let (sp, cp) = pitch.sin_cos();
    let x2 = x1 * cp - y1 * sp;
    let y2 = x1 * sp + y1 * cp;
    let lx = x2 - len * 0.52;
    let ly = y2 - ((x2 / len).clamp(0.0, 1.0) * PI).sin() * 1.4;
    let lz = z1;
    sd_ellipsoid(lx, ly, lz, len * 0.55, thick, wid)
}

// =========================================================================
// Unit Tests
// =========================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_premul_valid(rgba: &[u8], label: &str) -> usize {
        assert_eq!(rgba.len() % 4, 0, "{label}: byte length must be a multiple of 4");
        let mut visible = 0_usize;
        for (i, px) in rgba.chunks_exact(4).enumerate() {
            let [r, g, b, a] = [px[0], px[1], px[2], px[3]];
            assert!(
                r <= a && g <= a && b <= a,
                "{label}: premul violation at pixel {i}: rgba=({r}, {g}, {b}, {a})"
            );
            if a > 0 {
                visible += 1;
            }
        }
        visible
    }

    #[test]
    fn metadata_prices_and_layouts_match_v1() {
        let prices: Vec<u32> = CatBedSkin::ALL.iter().map(|s| s.price()).collect();
        assert_eq!(prices, vec![0, 10, 14, 20]);
        assert!(CatBedSkin::CloudCushion.is_free());
        assert!(!CatBedSkin::WoodTent.is_free());

        for skin in CatBedSkin::ALL {
            assert!(!skin.display_name().is_empty());
            assert!(!skin.short_name().is_empty());
            assert!(!skin.display_name_en().is_empty());
            assert!(!skin.short_name_en().is_empty());
            assert_eq!(CatBedSkin::from_name(skin.as_str()), Some(skin));
            assert_eq!(
                CatBedSkin::from_name(&skin.as_str().to_ascii_lowercase()),
                Some(skin)
            );
        }

        assert!(!CatBedLayout::Auto.resolve_is_double(false));
        assert!(CatBedLayout::Auto.resolve_is_double(true));
        assert!(!CatBedLayout::Single.resolve_is_double(true));
        assert!(CatBedLayout::Double.resolve_is_double(false));
    }

    #[test]
    fn all_skins_single_and_double_bake_valid_premul_layers() {
        for skin in CatBedSkin::ALL {
            for is_double in [false, true] {
                let baked = bake_cat_bed(skin, is_double, 0.78, 0.0);
                let expected_bytes = (baked.width as usize) * (baked.height as usize) * 4;
                assert!(baked.width > 0 && baked.height > 0);
                assert_eq!(baked.metrics.width, baked.width);
                assert_eq!(baked.metrics.height, baked.height);
                assert_eq!(baked.back_rgba.len(), expected_bytes);
                assert_eq!(baked.front_rgba.len(), expected_bytes);
                assert!(baked.metrics.front_lip_height > 0.0);
                assert!(baked.metrics.base_drag_guard_height > 0.0);

                let back_vis = assert_premul_valid(
                    &baked.back_rgba,
                    &format!("{skin:?}/{is_double}/back"),
                );
                let front_vis = assert_premul_valid(
                    &baked.front_rgba,
                    &format!("{skin:?}/{is_double}/front"),
                );
                assert!(back_vis > 100, "{skin:?}/{is_double}: back layer too sparse ({back_vis})");
                assert!(front_vis > 20, "{skin:?}/{is_double}: front layer too sparse ({front_vis})");

                // CatTree front layer MUST stay completely transparent well above 2F floor (y = 86).
                if skin == CatBedSkin::CatTree {
                    let top_cutoff_y =
                        (baked.metrics.bottom_y - 78.0 * baked.metrics.bake_scale).floor().max(0.0)
                            as u32;
                    let w = baked.width as usize;
                    for y in 0..top_cutoff_y.min(baked.height) {
                        for x in 0..baked.width {
                            let a = baked.front_rgba[(y as usize * w + x as usize) * 4 + 3];
                            assert_eq!(
                                a, 0,
                                "CatTree/{is_double}: front layer leaked above 2F floor at ({x}, {y}), alpha={a}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn night_warmth_and_cache_lru_behave_correctly() {
        let mut cache = CatBedBakeCache::new(2);
        assert!(cache.is_empty());

        let _ = cache.get_or_bake(CatBedSkin::CloudCushion, false, 0.78, 0.0);
        let _ = cache.get_or_bake(CatBedSkin::FruitJelly, false, 0.78, 0.0);
        assert_eq!(cache.len(), 2);

        // Touch CloudCushion so FruitJelly becomes LRU.
        let k_cloud = CatBedCacheKey::from_params(CatBedSkin::CloudCushion, false, 0.78, 0.0);
        let k_fruit = CatBedCacheKey::from_params(CatBedSkin::FruitJelly, false, 0.78, 0.0);
        assert!(cache.get(&k_cloud).is_some());

        // Inserting WoodTent (night on) evicts FruitJelly, retains CloudCushion.
        let tent_night = cache.get_or_bake(CatBedSkin::WoodTent, false, 0.78, 0.85);
        assert_premul_valid(&tent_night.back_rgba, "WoodTent/night/back");
        assert_premul_valid(&tent_night.front_rgba, "WoodTent/night/front");
        assert_eq!(cache.len(), 2);
        assert!(cache.get(&k_fruit).is_none());
        assert!(cache.get(&k_cloud).is_some());

        let tent_day = bake_cat_bed(CatBedSkin::WoodTent, false, 0.80, 0.0);
        let tent_night_cmp = bake_cat_bed(CatBedSkin::WoodTent, false, 0.80, 0.85);
        assert_ne!(
            tent_day.back_rgba, tent_night_cmp.back_rgba,
            "night warmth should alter WoodTent baked pixels"
        );

        // Verify smooth multi-level night_bucket progression for evening transitions.
        assert_eq!(night_bucket(0.0), 0);
        assert_eq!(night_bucket(0.25), 1);
        assert_eq!(night_bucket(0.50), 2);
        assert_eq!(night_bucket(0.75), 3);
        assert_eq!(night_bucket(1.0), 4);
        let k_dusk = CatBedBakeCache::make_key(CatBedSkin::WoodTent, false, 0.80, 0.50);
        let k_late = CatBedBakeCache::make_key(CatBedSkin::WoodTent, false, 0.80, 0.95);
        assert_ne!(k_dusk, k_late);
    }

    #[test]
    fn hidpi_scale_max_and_canvas_bounds_are_safe() {
        assert_eq!(scale_bucket(0.78), 16);
        assert_eq!(scale_bucket(1.50), 30);
        assert_eq!(scale_bucket(2.00), 40);
        assert_eq!(scale_bucket(2.50), 50);
        assert_eq!(scale_bucket(4.00), 50);

        for skin in CatBedSkin::ALL {
            for is_double in [false, true] {
                let (cw, ch) = compute_canvas_size(skin, is_double, 2.50);
                assert!(cw <= MAX_BAKE_CANVAS_DIM && ch <= MAX_BAKE_CANVAS_DIM);
                let metrics = BedGeometryMetrics::compute(skin, is_double, 2.50);
                assert!((metrics.scale - 2.50).abs() < 1e-5);
                assert_eq!((metrics.width, metrics.height), (cw, ch));
            }
        }

        let hidpi_baked = bake_cat_bed(CatBedSkin::CloudCushion, false, 2.00, 0.0);
        assert!((hidpi_baked.metrics.scale - 2.00).abs() < 1e-5);
        assert!(hidpi_baked.width <= MAX_BAKE_CANVAS_DIM);
        assert!(hidpi_baked.height <= MAX_BAKE_CANVAS_DIM);
        assert_premul_valid(&hidpi_baked.back_rgba, "CloudCushion/hidpi2x/back");
        assert_premul_valid(&hidpi_baked.front_rgba, "CloudCushion/hidpi2x/front");
    }
}
