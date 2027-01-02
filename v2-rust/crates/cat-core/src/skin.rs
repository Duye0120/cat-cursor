//! Built-in cat coat prototypes and physical proportion metrics.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u32)]
pub enum CatSkin {
    /// Seal-Point Siamese: slender silhouette, cream coat, espresso points, ice-blue glass eyes.
    #[default]
    Siamese = 0,
    /// Black-Smoke Ghost Tabby: cozy chonky silhouette, charcoal smoke stripes, lemon-green eyes.
    SmokyTabby = 1,
}

impl CatSkin {
    pub fn id(self) -> u32 {
        self as u32
    }

    pub fn display_name_zh(self) -> &'static str {
        match self {
            CatSkin::Siamese => "暹罗猫 (Siamese)",
            CatSkin::SmokyTabby => "黑烟狸花",
        }
    }

    pub fn all() -> [CatSkin; 2] {
        [CatSkin::Siamese, CatSkin::SmokyTabby]
    }
}

/// Built-in 3D SDF cat accessories (`0..=7` v1.0 legacy IDs preserved, `8..=10` DeskMew 2.0 additions).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u32)]
pub enum CatAccessory {
    #[default]
    None = 0,
    BellCollar = 1,
    Scarf = 2,
    Sunglasses = 3,
    PinkBow = 4,
    Tangerine = 5,
    Crown = 6,
    Headphones = 7,
    /// DeskMew 2.0: round thin black-frame scholar glasses (also Pomodoro focus signature).
    Glasses = 8,
    /// DeskMew 2.0: cozy warm caramel-oatmeal tilted painter beret.
    Beret = 9,
    /// DeskMew 2.0: sweet red strawberry hairclip with tiny green leaves by the left ear.
    Hairclip = 10,
}

impl CatAccessory {
    pub fn id(self) -> u32 {
        self as u32
    }

    pub fn name_zh(self) -> &'static str {
        self.display_name_zh()
    }

    pub fn name_en(self) -> &'static str {
        self.display_name_en()
    }

    pub fn display_name_zh(self) -> &'static str {
        match self {
            CatAccessory::None => "无配饰",
            CatAccessory::BellCollar => "铃铛项圈",
            CatAccessory::Scarf => "条纹围巾",
            CatAccessory::Sunglasses => "酷炫墨镜",
            CatAccessory::PinkBow => "粉色蝴蝶结",
            CatAccessory::Tangerine => "头顶小橘子",
            CatAccessory::Crown => "主子皇冠",
            CatAccessory::Headphones => "头戴耳机",
            CatAccessory::Glasses => "小黑框学霸眼镜",
            CatAccessory::Beret => "奶油画家贝雷帽",
            CatAccessory::Hairclip => "草莓小发夹",
        }
    }

    pub fn display_name_en(self) -> &'static str {
        match self {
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

    pub fn all() -> [CatAccessory; 11] {
        [
            CatAccessory::None,
            CatAccessory::BellCollar,
            CatAccessory::Scarf,
            CatAccessory::Sunglasses,
            CatAccessory::PinkBow,
            CatAccessory::Tangerine,
            CatAccessory::Crown,
            CatAccessory::Headphones,
            CatAccessory::Glasses,
            CatAccessory::Beret,
            CatAccessory::Hairclip,
        ]
    }
}

/// Per-breed skeletal proportion multipliers matching v1.0 (`GpuSdfRenderer` / `CatSdfRenderer`).
#[derive(Debug, Clone, Copy)]
pub struct BreedMetrics {
    pub torso_scale: f32,
    pub limb_scale: f32,
    pub tail_len_total: f32,
    pub tail_base_r: f32,
    pub tail_tip_r: f32,
    pub ear_len: f32,
    pub ear_offset_x: f32,
    pub ear_offset_y: f32,
    pub ear_splay_base: f32,
    pub head_scale: f32,
    pub whisker_len: f32,
}

impl BreedMetrics {
    pub fn for_skin(skin: CatSkin) -> Self {
        match skin {
            CatSkin::Siamese => Self {
                torso_scale: 0.89,
                limb_scale: 0.92,
                tail_len_total: 24.5,
                tail_base_r: 4.5,
                tail_tip_r: 3.7,
                ear_len: 18.4,
                ear_offset_x: 9.8,
                ear_offset_y: 9.4,
                ear_splay_base: 0.38,
                head_scale: 1.0,
                whisker_len: 15.5,
            },
            CatSkin::SmokyTabby => Self {
                torso_scale: 1.12,
                limb_scale: 1.06,
                tail_len_total: 23.0,
                tail_base_r: 4.9,
                tail_tip_r: 4.1,
                ear_len: 16.4,
                ear_offset_x: 10.5,
                ear_offset_y: 9.5,
                ear_splay_base: 0.36,
                head_scale: 1.0,
                whisker_len: 16.0,
            },
        }
    }
}
