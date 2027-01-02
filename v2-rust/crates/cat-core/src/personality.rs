//! 猫咪性格系统（1:1 对齐 v1 的 5 种性格与行为倾向参数）。
//!
//! 本模块保持纯 Rust 零外部运行时依赖，供动画、决策与双猫社交模块复用。

/// 猫咪性格枚举（对应 v1 的 5 种性格设定）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CatPersonality {
    /// 黏人戏精（对应 v1 `Chaotic` / 跑酷戏精）。
    Playful,
    /// 佛系懒猫（对应 v1 `Lazy`）。
    Lazy,
    /// 高冷主子（对应 v1 `Aloof`）。
    Tsundere,
    /// 粘人跟屁虫（对应 v1 `Clingy`）。
    Clingy,
    /// 好奇宝宝（对应 v1 `Curious`，默认主猫性格）。
    #[default]
    Curious,
}

impl CatPersonality {
    /// 返回全部 5 种性格的固定顺序数组。
    pub const fn all() -> [CatPersonality; 5] {
        [
            Self::Playful,
            Self::Lazy,
            Self::Tsundere,
            Self::Clingy,
            Self::Curious,
        ]
    }

    /// 返回面向中文界面的性格显示名称。
    pub const fn display_name_zh(self) -> &'static str {
        match self {
            Self::Playful => "黏人戏精",
            Self::Lazy => "佛系懒猫",
            Self::Tsundere => "高冷主子",
            Self::Clingy => "粘人跟屁虫",
            Self::Curious => "好奇宝宝",
        }
    }

    /// 默认主猫性格（活泼好奇）。
    pub const fn default_primary() -> Self {
        Self::Curious
    }

    /// 默认搭子猫性格（与默认主猫形成活泼 vs 佛系反差配对）。
    pub const fn default_partner() -> Self {
        Self::Lazy
    }

    /// 根据主猫性格推导反差搭子猫性格（对齐 v1 `ResolvePartnerPersonality`）。
    ///
    /// 活泼型（`Curious` / `Clingy` / `Playful`）配佛系懒猫；
    /// 安静型（`Lazy` / `Tsundere`）配粘人跟屁虫。
    pub const fn contrast_partner(self) -> Self {
        match self {
            Self::Curious | Self::Clingy | Self::Playful => Self::Lazy,
            Self::Lazy | Self::Tsundere => Self::Clingy,
        }
    }

    /// 切换到下一种性格（按 `all()` 顺序循环）。
    pub const fn next(self) -> Self {
        match self {
            Self::Playful => Self::Lazy,
            Self::Lazy => Self::Tsundere,
            Self::Tsundere => Self::Clingy,
            Self::Clingy => Self::Curious,
            Self::Curious => Self::Playful,
        }
    }

    /// 是否属于活泼型性格（更容易发起互拍/扑击与反差配对判断）。
    pub const fn is_lively(self) -> bool {
        matches!(self, Self::Playful | Self::Clingy | Self::Curious)
    }

    /// 获取该性格对应的行为参数配置。
    pub const fn profile(self) -> PersonalityProfile {
        match self {
            // basePlayRadius 对照 v1 (以 Curious = 84px 为 1.00 基准)：
            // Chaotic/Playful: 72/84 ≈ 0.86, Lazy: 108/84 ≈ 1.29,
            // Aloof/Tsundere: 96/84 ≈ 1.14, Clingy: 64/84 ≈ 0.76
            Self::Playful => PersonalityProfile {
                speed_mult: 1.22,
                accel_mult: 1.32,
                playfulness: 1.00,
                laziness: 0.30,
                affection: 0.78,
                social_drive: 0.95,
                chase_dist_mult: 0.86,
            },
            Self::Lazy => PersonalityProfile {
                speed_mult: 0.78,
                accel_mult: 0.72,
                playfulness: 0.28,
                laziness: 0.96,
                affection: 0.72,
                social_drive: 0.38,
                chase_dist_mult: 1.29,
            },
            Self::Tsundere => PersonalityProfile {
                speed_mult: 0.94,
                accel_mult: 0.95,
                playfulness: 0.42,
                laziness: 0.72,
                affection: 0.34,
                social_drive: 0.28,
                chase_dist_mult: 1.14,
            },
            Self::Clingy => PersonalityProfile {
                speed_mult: 1.06,
                accel_mult: 1.12,
                playfulness: 0.82,
                laziness: 0.22,
                affection: 0.98,
                social_drive: 0.86,
                chase_dist_mult: 0.76,
            },
            Self::Curious => PersonalityProfile {
                speed_mult: 1.00,
                accel_mult: 1.00,
                playfulness: 0.72,
                laziness: 0.45,
                affection: 0.75,
                social_drive: 0.70,
                chase_dist_mult: 1.00,
            },
        }
    }
}

/// 性格行为参数画像。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PersonalityProfile {
    /// 移动速度倍率（相对基准步态速度上限）。
    pub speed_mult: f32,
    /// 起步与转向敏捷度倍率。
    pub accel_mult: f32,
    /// 玩耍与黏人互动权重（`0.0..=1.0`）。
    pub playfulness: f32,
    /// 自主休息、趴卧与发呆倾向权重（`0.0..=1.0`）。
    pub laziness: f32,
    /// 抚摸易满足度（`0.0..=1.0`，越大越容易呼噜）。
    pub affection: f32,
    /// 双猫社交小剧场发起概率权重（`0.0..=1.0`）。
    pub social_drive: f32,
    /// 安全追逐距离倍率（相对默认好奇猫追逐半径）。
    pub chase_dist_mult: f32,
}

impl Default for PersonalityProfile {
    fn default() -> Self {
        CatPersonality::default_primary().profile()
    }
}

impl From<CatPersonality> for PersonalityProfile {
    fn from(value: CatPersonality) -> Self {
        value.profile()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_contains_five_unique_personalities_and_cycles_cleanly() {
        let all = CatPersonality::all();
        assert_eq!(all.len(), 5);
        for (idx, &p) in all.iter().enumerate() {
            assert_eq!(p.next(), all[(idx + 1) % all.len()]);
            assert!(!p.display_name_zh().is_empty());
            for (other_idx, &other) in all.iter().enumerate() {
                if idx != other_idx {
                    assert_ne!(p, other);
                }
            }
        }
    }

    #[test]
    fn defaults_and_contrast_pairing_match_v1_design() {
        let primary = CatPersonality::default_primary();
        let partner = CatPersonality::default_partner();
        assert_eq!(primary, CatPersonality::Curious);
        assert_eq!(partner, CatPersonality::Lazy);
        assert_ne!(primary, partner);

        assert_eq!(CatPersonality::Playful.contrast_partner(), CatPersonality::Lazy);
        assert_eq!(CatPersonality::Clingy.contrast_partner(), CatPersonality::Lazy);
        assert_eq!(CatPersonality::Curious.contrast_partner(), CatPersonality::Lazy);
        assert_eq!(CatPersonality::Lazy.contrast_partner(), CatPersonality::Clingy);
        assert_eq!(CatPersonality::Tsundere.contrast_partner(), CatPersonality::Clingy);
    }

    #[test]
    fn display_names_zh_match_expected_labels() {
        assert_eq!(CatPersonality::Playful.display_name_zh(), "黏人戏精");
        assert_eq!(CatPersonality::Lazy.display_name_zh(), "佛系懒猫");
        assert_eq!(CatPersonality::Tsundere.display_name_zh(), "高冷主子");
        assert_eq!(CatPersonality::Clingy.display_name_zh(), "粘人跟屁虫");
        assert_eq!(CatPersonality::Curious.display_name_zh(), "好奇宝宝");
    }

    #[test]
    fn profiles_are_finite_positive_and_preserve_relative_traits() {
        for p in CatPersonality::all() {
            let prof = p.profile();
            assert!(prof.speed_mult.is_finite() && prof.speed_mult > 0.0);
            assert!(prof.accel_mult.is_finite() && prof.accel_mult > 0.0);
            assert!(prof.chase_dist_mult.is_finite() && prof.chase_dist_mult > 0.0);
            assert!((0.0..=1.0).contains(&prof.playfulness));
            assert!((0.0..=1.0).contains(&prof.laziness));
            assert!((0.0..=1.0).contains(&prof.affection));
            assert!((0.0..=1.0).contains(&prof.social_drive));
        }

        let playful = CatPersonality::Playful.profile();
        let lazy = CatPersonality::Lazy.profile();
        let tsundere = CatPersonality::Tsundere.profile();
        let clingy = CatPersonality::Clingy.profile();
        let curious = CatPersonality::Curious.profile();

        assert!(playful.speed_mult > curious.speed_mult);
        assert!(curious.speed_mult > lazy.speed_mult);
        assert!(playful.accel_mult > lazy.accel_mult);
        assert!(lazy.laziness > curious.laziness);
        assert!(clingy.affection > tsundere.affection);
        assert!(clingy.chase_dist_mult < curious.chase_dist_mult);
        assert!(curious.chase_dist_mult < lazy.chase_dist_mult);
        assert!(playful.social_drive > tsundere.social_drive);
        assert_eq!(PersonalityProfile::from(CatPersonality::Curious), curious);
        assert_eq!(PersonalityProfile::default(), curious);
    }
}
