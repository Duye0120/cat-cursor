//! Pure Rust, zero-external-dependency configuration persistence (`catcursor.ini`)
//! and 20-entry Easter egg discovery log (16 v1 + 4 DeskMew 2.0), 1:1 compatible with CatCursor v1.
//!
//! No `serde`, `windows`, or `wgpu` dependencies. Safe for cross-platform reuse.

use std::collections::HashSet;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;
use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::personality::CatPersonality;
use crate::skin::{CatAccessory, CatSkin};

/// Default fish balance granted to a first-time user (matches v1 `LoadSettings`).
pub const INITIAL_FISH_COUNT: u32 = 12;

/// Daily quiet cross-day bonus fish grant (matches v1 `LoadSettings`).
pub const DAILY_FISH_BONUS: u32 = 5;

/// Fish cost for feeding one treat stick (matches v1 `TreatStickCost`).
pub const TREAT_STICK_COST: u32 = 2;

/// One-time fish reward for discovering a new Easter egg (matches v1 `EggRewardFish`).
pub const EGG_REWARD_FISH: u32 = 3;

/// Valid scale bounds (matches v1 `LoadSettings`).
pub const MIN_SCALE: f32 = 0.50;
pub const MAX_SCALE: f32 = 1.50;
pub const DEFAULT_SCALE: f32 = 0.78;

/// Valid horizontal anchor ratio bounds for the corner cat bed (matches v1 `Clamp`).
pub const MIN_CAT_BED_X_RATIO: f32 = 0.04;
pub const MAX_CAT_BED_X_RATIO: f32 = 0.96;
pub const DEFAULT_CAT_BED_X_RATIO: f32 = 0.80;

/// Default display name for the primary cat (DeskMew 2.0).
pub const DEFAULT_PRIMARY_NAME: &str = "旺仔";

/// Default display name for the partner cat (DeskMew 2.0).
pub const DEFAULT_PARTNER_NAME: &str = "十四";

/// Built-in preset cat nicknames offered in DeskMew 2.0 quick-pick menus.
pub const PRESET_CAT_NAMES: &[&str] = &[
    "旺仔", "十四", "咪咪", "汤圆", "年糕", "煤球", "布丁", "团子", "橘座", "麻薯",
];

/// Sanitizes a custom cat nickname by stripping control characters (including newlines),
/// trimming surrounding whitespace, truncating to at most 16 Unicode characters to prevent
/// UI overflow, and falling back to `fallback` if empty.
pub fn sanitize_cat_name(raw: &str, fallback: &str) -> String {
    let cleaned: String = raw.chars().filter(|c| !c.is_control()).collect();
    let truncated: String = cleaned.trim().chars().take(16).collect();
    let final_name = truncated.trim_end();
    if final_name.is_empty() {
        fallback.to_string()
    } else {
        final_name.to_string()
    }
}

static TMP_SAVE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Returns the fish-treat unlock price for a 3D accessory (`0` = free).
pub const fn accessory_price(acc: CatAccessory) -> u32 {
    match acc {
        CatAccessory::Tangerine => 8,
        CatAccessory::Crown => 15,
        CatAccessory::Headphones => 20,
        CatAccessory::Glasses => 8,
        CatAccessory::Beret => 12,
        CatAccessory::Hairclip => 10,
        CatAccessory::None
        | CatAccessory::BellCollar
        | CatAccessory::Scarf
        | CatAccessory::Sunglasses
        | CatAccessory::PinkBow => 0,
    }
}

/// Cursor follow physics preset (1:1 with v1 `FollowMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FollowMode {
    #[default]
    YarnChase,
    Snappy,
    InstantLock,
    Chase,
}

impl FollowMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::YarnChase => "YarnChase",
            Self::Snappy => "Snappy",
            Self::InstantLock => "InstantLock",
            Self::Chase => "Chase",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        if s.eq_ignore_ascii_case("Snappy") {
            Some(Self::Snappy)
        } else if s.eq_ignore_ascii_case("InstantLock") {
            Some(Self::InstantLock)
        } else if s.eq_ignore_ascii_case("Chase") {
            Some(Self::Chase)
        } else if s.eq_ignore_ascii_case("YarnChase") {
            Some(Self::YarnChase)
        } else {
            None
        }
    }
}

impl fmt::Display for FollowMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for FollowMode {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s).ok_or(())
    }
}

/// Corner cat bed 3D skin (1:1 with v1 `CatBedSkin`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u32)]
pub enum CatBedSkin {
    #[default]
    CloudCushion = 0,
    WoodTent = 1,
    FruitJelly = 2,
    CatTree = 3,
}

impl CatBedSkin {
    pub const ALL: [CatBedSkin; 4] = [
        Self::CloudCushion,
        Self::WoodTent,
        Self::FruitJelly,
        Self::CatTree,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CloudCushion => "CloudCushion",
            Self::WoodTent => "WoodTent",
            Self::FruitJelly => "FruitJelly",
            Self::CatTree => "CatTree",
        }
    }

    pub const fn price(self) -> u32 {
        match self {
            Self::CloudCushion => 0,
            Self::WoodTent => 10,
            Self::FruitJelly => 14,
            Self::CatTree => 20,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        if s.eq_ignore_ascii_case("WoodTent") {
            Some(Self::WoodTent)
        } else if s.eq_ignore_ascii_case("FruitJelly") {
            Some(Self::FruitJelly)
        } else if s.eq_ignore_ascii_case("CatTree") {
            Some(Self::CatTree)
        } else if s.eq_ignore_ascii_case("CloudCushion") {
            Some(Self::CloudCushion)
        } else {
            None
        }
    }
}

impl fmt::Display for CatBedSkin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for CatBedSkin {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s).ok_or(())
    }
}

/// Corner cat bed seat layout mode (1:1 with v1 `CatBedLayout`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CatBedLayout {
    #[default]
    Auto,
    Single,
    Double,
}

impl CatBedLayout {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Single => "single",
            Self::Double => "double",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        if s.eq_ignore_ascii_case("single") {
            Some(Self::Single)
        } else if s.eq_ignore_ascii_case("double") {
            Some(Self::Double)
        } else if s.eq_ignore_ascii_case("auto") {
            Some(Self::Auto)
        } else {
            None
        }
    }
}

impl fmt::Display for CatBedLayout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for CatBedLayout {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s).ok_or(())
    }
}

/// Late-night cozy lamp ambient mode (1:1 with v1 `night_glow_mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum NightGlowMode {
    #[default]
    Auto,
    On,
    Off,
}

impl NightGlowMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::On => "on",
            Self::Off => "off",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        if s.eq_ignore_ascii_case("on") {
            Some(Self::On)
        } else if s.eq_ignore_ascii_case("off") {
            Some(Self::Off)
        } else if s.eq_ignore_ascii_case("auto") {
            Some(Self::Auto)
        } else {
            None
        }
    }
}

impl fmt::Display for NightGlowMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for NightGlowMode {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s).ok_or(())
    }
}

/// Desktop micro-weather particle mode (1:1 with v1 `weather_mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum WeatherMode {
    #[default]
    Off,
    Auto,
    Rain,
    Snow,
    Firefly,
}

impl WeatherMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Auto => "auto",
            Self::Rain => "rain",
            Self::Snow => "snow",
            Self::Firefly => "firefly",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        if s.eq_ignore_ascii_case("rain") {
            Some(Self::Rain)
        } else if s.eq_ignore_ascii_case("snow") {
            Some(Self::Snow)
        } else if s.eq_ignore_ascii_case("firefly") {
            Some(Self::Firefly)
        } else if s.eq_ignore_ascii_case("auto") {
            Some(Self::Auto)
        } else if s.eq_ignore_ascii_case("off") {
            Some(Self::Off)
        } else {
            None
        }
    }
}

impl fmt::Display for WeatherMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for WeatherMode {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s).ok_or(())
    }
}

/// Static metadata entry for a single Easter egg in the Discovery Log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EggMeta {
    pub id: EggId,
    pub key: &'static str,
    pub title_zh: &'static str,
    pub title_en: &'static str,
    pub comment_zh: &'static str,
    pub comment_en: &'static str,
    pub hint_zh: &'static str,
    pub hint_en: &'static str,
    pub emoji: &'static str,
}

/// Complete 20-entry Easter egg registry (16 v1 IDs preserved 1:1 + 4 DeskMew 2.0 additions).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EggId {
    WindowMagnet = 0,
    WindowPopUp = 1,
    LiquidPancake = 2,
    PaperGameOver = 3,
    FlingBite = 4,
    PortalHop = 5,
    TreatLick = 6,
    LaserHunt = 7,
    CatBoxPlay = 8,
    EdgePeekaboo = 9,
    YarnBallSoccer = 10,
    MidnightCompanion = 11,
    ClipboardCourier = 12,
    GlassBoop = 13,
    FishTugOfWar = 14,
    SpiderRighting = 15,
    ButtWigglePounce = 16,
    SunbeamNap = 17,
    FocusBuddy = 18,
    AiCoPilot = 19,
}

impl EggId {
    /// Fixed canonical-ordered list of all 20 Easter eggs (`0..=15` v1 order preserved 1:1).
    pub const ALL: [EggId; 20] = [
        Self::WindowMagnet,
        Self::WindowPopUp,
        Self::LiquidPancake,
        Self::PaperGameOver,
        Self::FlingBite,
        Self::PortalHop,
        Self::TreatLick,
        Self::LaserHunt,
        Self::CatBoxPlay,
        Self::EdgePeekaboo,
        Self::YarnBallSoccer,
        Self::MidnightCompanion,
        Self::ClipboardCourier,
        Self::GlassBoop,
        Self::FishTugOfWar,
        Self::SpiderRighting,
        Self::ButtWigglePounce,
        Self::SunbeamNap,
        Self::FocusBuddy,
        Self::AiCoPilot,
    ];

    /// Total number of Easter eggs in the Discovery Log (`20`).
    pub const TOTAL: usize = Self::ALL.len();

    /// Exact string identifier persisted in `catcursor.ini` (`discovered_eggs`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::WindowMagnet => "WindowMagnet",
            Self::WindowPopUp => "WindowPopUp",
            Self::LiquidPancake => "LiquidPancake",
            Self::PaperGameOver => "PaperGameOver",
            Self::FlingBite => "FlingBite",
            Self::PortalHop => "PortalHop",
            Self::TreatLick => "TreatLick",
            Self::LaserHunt => "LaserHunt",
            Self::CatBoxPlay => "CatBoxPlay",
            Self::EdgePeekaboo => "EdgePeekaboo",
            Self::YarnBallSoccer => "YarnBallSoccer",
            Self::MidnightCompanion => "MidnightCompanion",
            Self::ClipboardCourier => "ClipboardCourier",
            Self::GlassBoop => "GlassBoop",
            Self::FishTugOfWar => "FishTugOfWar",
            Self::SpiderRighting => "SpiderRighting",
            Self::ButtWigglePounce => "ButtWigglePounce",
            Self::SunbeamNap => "SunbeamNap",
            Self::FocusBuddy => "FocusBuddy",
            Self::AiCoPilot => "AiCoPilot",
        }
    }

    /// Alias of [`Self::as_str`] returning the canonical persisted egg ID.
    pub const fn id(self) -> &'static str {
        self.as_str()
    }

    /// Strict case-sensitive parser matching v1 `IsValidEggId` (`StringComparison.Ordinal`).
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "WindowMagnet" => Some(Self::WindowMagnet),
            "WindowPopUp" => Some(Self::WindowPopUp),
            "LiquidPancake" => Some(Self::LiquidPancake),
            "PaperGameOver" => Some(Self::PaperGameOver),
            "FlingBite" => Some(Self::FlingBite),
            "PortalHop" => Some(Self::PortalHop),
            "TreatLick" => Some(Self::TreatLick),
            "LaserHunt" => Some(Self::LaserHunt),
            "CatBoxPlay" => Some(Self::CatBoxPlay),
            "EdgePeekaboo" => Some(Self::EdgePeekaboo),
            "YarnBallSoccer" => Some(Self::YarnBallSoccer),
            "MidnightCompanion" => Some(Self::MidnightCompanion),
            "ClipboardCourier" => Some(Self::ClipboardCourier),
            "GlassBoop" => Some(Self::GlassBoop),
            "FishTugOfWar" => Some(Self::FishTugOfWar),
            "SpiderRighting" => Some(Self::SpiderRighting),
            "ButtWigglePounce" => Some(Self::ButtWigglePounce),
            "SunbeamNap" => Some(Self::SunbeamNap),
            "FocusBuddy" => Some(Self::FocusBuddy),
            "AiCoPilot" => Some(Self::AiCoPilot),
            _ => None,
        }
    }

    /// Alias of [`Self::from_str`] for strict case-sensitive egg ID lookup.
    pub fn from_id(s: &str) -> Option<Self> {
        Self::from_str(s)
    }

    /// Localized Chinese title matching v1 `AllEggs` plus DeskMew 2.0 entries.
    pub const fn title_zh(self) -> &'static str {
        match self {
            Self::WindowMagnet => "抱上窗台",
            Self::WindowPopUp => "托盘蹦床",
            Self::LiquidPancake => "猫是液体",
            Self::PaperGameOver => "降维纸片",
            Self::FlingBite => "惹毛咬一口",
            Self::PortalHop => "空间小猫洞",
            Self::TreatLick => "猫条哄主子",
            Self::LaserHunt => "追光猎手",
            Self::CatBoxPlay => "温暖猫窝",
            Self::EdgePeekaboo => "门框躲猫猫",
            Self::YarnBallSoccer => "桌面足球队",
            Self::MidnightCompanion => "深夜守夜人",
            Self::ClipboardCourier => "代码搬运工",
            Self::GlassBoop => "打破次元壁",
            Self::FishTugOfWar => "鱼干拔河赛",
            Self::SpiderRighting => "牛顿已下线",
            Self::ButtWigglePounce => "扭臀神扑",
            Self::SunbeamNap => "阳光打盹",
            Self::FocusBuddy => "番茄伴工",
            Self::AiCoPilot => "AI 搭子",
        }
    }

    /// Localized English title matching v1 `AllEggs` plus DeskMew 2.0 entries.
    pub const fn title_en(self) -> &'static str {
        match self {
            Self::WindowMagnet => "Window Perch",
            Self::WindowPopUp => "Trampoline Pop",
            Self::LiquidPancake => "Liquid Cat",
            Self::PaperGameOver => "Paper Mode",
            Self::FlingBite => "Angry Chomp",
            Self::PortalHop => "Portal Hop",
            Self::TreatLick => "Treat Time",
            Self::LaserHunt => "Laser Hunter",
            Self::CatBoxPlay => "Cozy Cat Bed",
            Self::EdgePeekaboo => "Edge Peek-a-Boo",
            Self::YarnBallSoccer => "Desktop Soccer",
            Self::MidnightCompanion => "Night Watch",
            Self::ClipboardCourier => "Code Courier",
            Self::GlassBoop => "Glass Boop",
            Self::FishTugOfWar => "Fish Tug-of-War",
            Self::SpiderRighting => "Gravity Off",
            Self::ButtWigglePounce => "Butt-Wiggle Pounce",
            Self::SunbeamNap => "Sunbeam Nap",
            Self::FocusBuddy => "Focus Buddy",
            Self::AiCoPilot => "AI Co-Pilot",
        }
    }

    /// Discovery flavor comment matching v1 `AllEggs` plus DeskMew 2.0 entries.
    pub const fn comment_zh(self) -> &'static str {
        match self {
            Self::WindowMagnet => "被轻轻松松放上窗口顶栏啦",
            Self::WindowPopUp => "把窗口往上猛推，弹飞猫猫啦！",
            Self::LiquidPancake => "挤到屏幕顶边就摊成猫饼啦",
            Self::PaperGameOver => "被压扁成 2D 纸片飘落，天使复活！",
            Self::FlingBite => "甩飞主子，结果被追过来咬一口！",
            Self::PortalHop => "咻——穿过远距离空间小猫洞！",
            Self::TreatLick => "一根猫条，呼噜呼噜全舔光！",
            Self::LaserHunt => "小红点跑再快也逃不过猫爪！",
            Self::CatBoxPlay => "拎回猫窝安心打盹，才是桌面的正确打开方式",
            Self::EdgePeekaboo => "假装没被发现，其实耳朵全露馅了",
            Self::YarnBallSoccer => "自己拍球自己追，两只猫能踢一整局",
            Self::MidnightCompanion => "夜深了，暖暖台灯下还有我陪着你",
            Self::ClipboardCourier => "复制时小猫嘴里横叼一条小鱼干替你搬运，粘贴时潇洒甩给你",
            Self::GlassBoop => "哈一口白雾，再按上一枚粉嫩梅花印",
            Self::FishTugOfWar => "只要鱼干够大，两只猫能原地拔河扯两半",
            Self::SpiderRighting => "爬墙倒挂天花板，松爪空中 180° 优雅翻正",
            Self::ButtWigglePounce => "锁定目标前摇屁屁蓄力，一击扑中！",
            Self::SunbeamNap => "晒着午后暖阳翻肚皮，世界都慢了下来",
            Self::FocusBuddy => "戴上小黑框眼镜，安安静静陪你拿下这一局！",
            Self::AiCoPilot => "你和 AI 并肩写代码时，它也在桌角认真围观加油",
        }
    }

    /// Localized English discovery flavor comment matching `title_en`.
    pub const fn comment_en(self) -> &'static str {
        match self {
            Self::WindowMagnet => "Comfortably perched right onto a window title bar!",
            Self::WindowPopUp => "Shoved the window upward and launched the cat like a trampoline!",
            Self::LiquidPancake => "Squished against the top of the screen and melted into a cat pancake!",
            Self::PaperGameOver => "Flattened into a 2D paper sticker and floated back as an angel!",
            Self::FlingBite => "Flung the kitty away and got chased down for a playful revenge chomp!",
            Self::PortalHop => "Whoosh—warped straight through a long-distance cat portal!",
            Self::TreatLick => "Purred nonstop and licked an entire creamy treat stick clean!",
            Self::LaserHunt => "No matter how fast the red dot zips, those paws never give up!",
            Self::CatBoxPlay => "Tucked into the cozy corner cat bed for a peaceful desktop nap.",
            Self::EdgePeekaboo => "Pretending to stay hidden, even though those ears gave everything away!",
            Self::YarnBallSoccer => "Swatted the yarn ball and chased it down—two cats can play a whole match!",
            Self::MidnightCompanion => "Late at night, I am still keeping you company beneath the warm desk lamp.",
            Self::ClipboardCourier => "Carried a dried fish across on copy and delivered it with flair on paste!",
            Self::GlassBoop => "Breathed a cloud of warm mist onto the glass and stamped a rosy paw print!",
            Self::FishTugOfWar => "Give two cats a giant golden dried fish and they will tug it right in half!",
            Self::SpiderRighting => "Climbed the wall, walked upside-down, and pulled a 180-degree midair landing!",
            Self::ButtWigglePounce => "Wiggled its tail end to lock on, then sprang into a bullseye pounce!",
            Self::SunbeamNap => "Rolled belly-up in a warm patch of afternoon sun—time itself slowed down.",
            Self::FocusBuddy => "Slipped on its scholar glasses and quietly kept you company through the sprint!",
            Self::AiCoPilot => "While you and AI coded side by side, it watched attentively and cheered from the desk!",
        }
    }

    /// Discovery hint matching v1 `AllEggs` plus DeskMew 2.0 entries.
    pub const fn hint_zh(self) -> &'static str {
        match self {
            Self::WindowMagnet => "试试把小猫拎到窗口顶栏附近松手",
            Self::WindowPopUp => "趁小猫趴在窗上，把窗口向上快推",
            Self::LiquidPancake => "把趴着小猫的窗口一直顶向屏幕顶部",
            Self::PaperGameOver => "继续猛顶窗口，把猫猫彻底压扁试试",
            Self::FlingBite => "猛甩载着小猫的窗口看看它会怎样",
            Self::PortalHop => "让小猫远距离跳去窗台或任务栏",
            Self::TreatLick => "喂小猫一根猫条，等它把猫条舔完",
            Self::LaserHunt => "打开激光笔逗猫，陪它多追一会儿",
            Self::CatBoxPlay => "拎起小猫放进角落猫窝，或点击猫窝与它互动",
            Self::EdgePeekaboo => "把鼠标移向屏幕边缘偷偷探头的小猫",
            Self::YarnBallSoccer => "从托盘或设置页扔出一颗毛线球陪它玩",
            Self::MidnightCompanion => "在深夜时段或设置页开启深夜暖光氛围",
            Self::ClipboardCourier => "按下 Ctrl+C 再 Ctrl+V 让小猫叼着小鱼干替你搬运",
            Self::GlassBoop => "等待小猫贴近屏幕玻璃，或从菜单点贴贴屏幕",
            Self::FishTugOfWar => "从托盘或猫窝右键扔出一条金色大鱼干",
            Self::SpiderRighting => "从托盘或猫窝右键触发蜘蛛猫爬墙翻正",
            Self::ButtWigglePounce => "鼠标在远处停顿片刻，或用激光笔/毛线球逗它蓄力扑击",
            Self::SunbeamNap => "白天等一束阳光洒进桌角，或在菜单里手动「洒一束阳光」",
            Self::FocusBuddy => "在托盘或设置页开启「陪我专注」，一起完成一轮番茄钟",
            Self::AiCoPilot => "开启本机 AI 搭子感知，在 AI 工作完工蹦跶或点击 AI 状态体验",
        }
    }

    /// Localized English discovery hint matching `title_en`.
    pub const fn hint_en(self) -> &'static str {
        match self {
            Self::WindowMagnet => "Try dropping the cat near the top edge of a desktop window.",
            Self::WindowPopUp => "While the cat perches on a window, push the window upward quickly.",
            Self::LiquidPancake => "Push a window carrying the cat all the way to the top edge of the screen.",
            Self::PaperGameOver => "Keep pushing the window against the top edge until the cat goes totally flat.",
            Self::FlingBite => "Shake or fling a window while the cat is resting on top of it.",
            Self::PortalHop => "Let the cat make a long-distance hop to a window ledge or the taskbar.",
            Self::TreatLick => "Feed the cat a creamy treat stick and wait until it finishes licking.",
            Self::LaserHunt => "Turn on the laser pointer and let the cat chase the red dot for a bit.",
            Self::CatBoxPlay => "Carry the cat into the corner cat bed, or click the bed to interact.",
            Self::EdgePeekaboo => "Move your cursor toward the cat peeking shyly from the screen edge.",
            Self::YarnBallSoccer => "Toss out a yarn ball from the tray or settings to play soccer.",
            Self::MidnightCompanion => "Spend a quiet moment together late at night, or enable Night Glow in settings.",
            Self::ClipboardCourier => "Press Ctrl+C then Ctrl+V to let the cat courier your clipboard with a dried fish.",
            Self::GlassBoop => "Wait for the cat to boop the screen glass, or trigger Screen Boop from the menu.",
            Self::FishTugOfWar => "Toss a golden dried fish from the tray or the cat bed context menu.",
            Self::SpiderRighting => "Trigger Spider-Cat wall climb from the tray or the cat bed context menu.",
            Self::ButtWigglePounce => "Pause your cursor at a distance, or tease it with a laser or yarn ball to charge a pounce.",
            Self::SunbeamNap => "Wait for a warm sunbeam to land on your desk by day, or summon one from the menu.",
            Self::FocusBuddy => "Start Focus Mode from the tray or settings and finish a Pomodoro round together.",
            Self::AiCoPilot => "Enable local AI Co-Pilot awareness, then watch it cheer an AI finish or click its AI status.",
        }
    }

    /// Badge emoji icon representing the egg in UI lists.
    pub const fn emoji(self) -> &'static str {
        match self {
            Self::WindowMagnet => "🪟",
            Self::WindowPopUp => "🚀",
            Self::LiquidPancake => "🥞",
            Self::PaperGameOver => "📄",
            Self::FlingBite => "💢",
            Self::PortalHop => "🌀",
            Self::TreatLick => "🍖",
            Self::LaserHunt => "🔴",
            Self::CatBoxPlay => "🛏️",
            Self::EdgePeekaboo => "👀",
            Self::YarnBallSoccer => "🧶",
            Self::MidnightCompanion => "🌙",
            Self::ClipboardCourier => "📋",
            Self::GlassBoop => "🐾",
            Self::FishTugOfWar => "🐟",
            Self::SpiderRighting => "🕷️",
            Self::ButtWigglePounce => "🎯",
            Self::SunbeamNap => "☀️",
            Self::FocusBuddy => "🍅",
            Self::AiCoPilot => "🤖",
        }
    }

    /// Returns the full static metadata record for this egg.
    pub const fn meta(self) -> EggMeta {
        EggMeta {
            id: self,
            key: self.as_str(),
            title_zh: self.title_zh(),
            title_en: self.title_en(),
            comment_zh: self.comment_zh(),
            comment_en: self.comment_en(),
            hint_zh: self.hint_zh(),
            hint_en: self.hint_en(),
            emoji: self.emoji(),
        }
    }
}

impl fmt::Display for EggId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for EggId {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        EggId::from_str(s).ok_or(())
    }
}

/// Bitmask-backed, idempotent Discovery Log for all 20 Easter eggs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct DiscoveryLog {
    bits: u32,
}

impl DiscoveryLog {
    pub const fn new() -> Self {
        Self { bits: 0 }
    }

    #[inline]
    const fn bit(id: EggId) -> u32 {
        1u32 << (id as u8)
    }

    /// Marks an egg as discovered.
    ///
    /// Returns `true` if this was the first time discovering `id` (caller should grant
    /// [`EGG_REWARD_FISH`] = `+3` fish), or `false` if it was already unlocked.
    pub fn discover(&mut self, id: EggId) -> bool {
        let mask = Self::bit(id);
        if (self.bits & mask) != 0 {
            return false;
        }
        self.bits |= mask;
        true
    }

    /// Marks an egg as discovered and grants `+3` fish to `fish_balance` on first discovery.
    pub fn discover_with_reward(&mut self, id: EggId, fish_balance: &mut u32) -> bool {
        if self.discover(id) {
            *fish_balance = fish_balance.saturating_add(EGG_REWARD_FISH);
            true
        } else {
            false
        }
    }

    /// Returns whether `id` has been discovered.
    pub const fn is_discovered(&self, id: EggId) -> bool {
        (self.bits & Self::bit(id)) != 0
    }

    /// Number of discovered unique eggs (`0..=20`).
    pub const fn count(&self) -> usize {
        self.bits.count_ones() as usize
    }

    /// Total number of eggs in the catalog (`20`).
    pub const fn total(&self) -> usize {
        EggId::TOTAL
    }

    /// Iterates discovered eggs in canonical v1 `EggId::ALL` order.
    pub fn iter(&self) -> impl Iterator<Item = EggId> + '_ {
        EggId::ALL
            .into_iter()
            .filter(|&id| self.is_discovered(id))
    }

    /// Serializes discovered eggs as a deduplicated comma-separated string in v1 order.
    pub fn to_csv(&self) -> String {
        let mut out = String::new();
        for id in EggId::ALL {
            if self.is_discovered(id) {
                if !out.is_empty() {
                    out.push(',');
                }
                out.push_str(id.as_str());
            }
        }
        out
    }

    /// Deserializes a comma-separated egg list, ignoring whitespace, empty entries,
    /// duplicates, and unknown/legacy egg IDs.
    pub fn from_csv(csv: &str) -> Self {
        let mut log = Self::new();
        for raw in csv.split(',') {
            let trimmed = raw.trim();
            if let Some(id) = EggId::from_str(trimmed) {
                log.discover(id);
            }
        }
        log
    }
}

/// Result of loading a configuration file from disk, distinguishing first-run
/// absence from unreadable or corrupted files so callers never silently clobber
/// existing user data with defaults.
#[derive(Debug, Clone, PartialEq)]
pub enum ConfigLoadOutcome {
    Loaded(CatConfig),
    NotFound(CatConfig),
    Corrupted { fallback: CatConfig, error: String },
}

/// Complete persistent application configuration, 1:1 compatible with v1 `catcursor.ini`.
#[derive(Debug, Clone, PartialEq)]
pub struct CatConfig {
    pub skin: CatSkin,
    /// Preserves `"custom:<name>"` skins from v1 configs so round-trips remain lossless.
    pub custom_skin_name: Option<String>,
    /// `None` maps to v1 `partner_skin=-1` (smart auto-pair).
    pub partner_skin: Option<CatSkin>,
    pub accessory: CatAccessory,
    pub partner_accessory: CatAccessory,
    pub personality: CatPersonality,
    /// `None` maps to v1 `partner_personality=Auto` (auto contrast pairing).
    pub partner_personality: Option<CatPersonality>,
    pub scale: f32,
    pub follow_mode: FollowMode,
    pub dual_cat_enabled: bool,
    /// Defaults to `true` (muted; v1 `sound=0`).
    pub sound_muted: bool,
    /// Launch on OS login (v2 explicit toggle; defaults to `false`).
    pub auto_start: bool,
    pub keyboard_enabled: bool,
    pub ime_avoid_enabled: bool,
    pub fatigue_enabled: bool,
    pub window_perch_enabled: bool,
    pub shoo_enabled: bool,
    pub click_through: bool,
    pub autohide_fullscreen: bool,
    pub show_bones: bool,
    pub is_chinese: bool,
    pub fish_count: u32,
    pub unlocked_accessories: HashSet<CatAccessory>,
    pub unlocked_bed_skins: HashSet<CatBedSkin>,
    /// Corner cat bed visibility (migrates legacy `cat_box_enabled`).
    pub cat_bed_enabled: bool,
    pub cat_bed_skin: CatBedSkin,
    pub cat_bed_layout: CatBedLayout,
    /// Horizontal cat bed anchor ratio clamped to `[0.04, 0.96]` (migrates `cat_box_x_ratio`).
    pub cat_bed_x_ratio: f32,
    /// Defaults to `false` to prevent unexpected big-egg interruptions during work (Plan B).
    pub auto_big_eggs_enabled: bool,
    pub micro_weather_mode: WeatherMode,
    pub night_glow_mode: NightGlowMode,
    pub music_vibe_enabled: bool,
    pub discovered_eggs: DiscoveryLog,
    pub last_daily_fish_date: String,
    /// Custom display nickname for the primary cat (defaults to `"旺仔"`).
    pub primary_name: String,
    /// Custom display nickname for the partner cat (defaults to `"十四"`).
    pub partner_name: String,
    /// Local AI Co-Pilot ambient status awareness toggle (defaults to `true`).
    pub ai_monitor_enabled: bool,
    /// Automatic daytime sunbeam spot scheduling toggle (defaults to `true`).
    pub sunbeam_auto_enabled: bool,
}

impl Default for CatConfig {
    fn default() -> Self {
        let mut unlocked_bed_skins = HashSet::new();
        unlocked_bed_skins.insert(CatBedSkin::CloudCushion);

        Self {
            skin: CatSkin::Siamese,
            custom_skin_name: None,
            partner_skin: None,
            accessory: CatAccessory::None,
            partner_accessory: CatAccessory::None,
            personality: CatPersonality::Curious,
            partner_personality: None,
            scale: DEFAULT_SCALE,
            follow_mode: FollowMode::YarnChase,
            dual_cat_enabled: false,
            sound_muted: true,
            auto_start: false,
            keyboard_enabled: true,
            ime_avoid_enabled: true,
            fatigue_enabled: true,
            window_perch_enabled: true,
            shoo_enabled: true,
            click_through: false,
            autohide_fullscreen: true,
            show_bones: false,
            is_chinese: true,
            fish_count: INITIAL_FISH_COUNT,
            unlocked_accessories: HashSet::new(),
            unlocked_bed_skins,
            cat_bed_enabled: true,
            cat_bed_skin: CatBedSkin::CloudCushion,
            cat_bed_layout: CatBedLayout::Auto,
            cat_bed_x_ratio: DEFAULT_CAT_BED_X_RATIO,
            auto_big_eggs_enabled: false,
            micro_weather_mode: WeatherMode::Off,
            night_glow_mode: NightGlowMode::Auto,
            music_vibe_enabled: true,
            discovered_eggs: DiscoveryLog::new(),
            last_daily_fish_date: String::new(),
            primary_name: DEFAULT_PRIMARY_NAME.to_string(),
            partner_name: DEFAULT_PARTNER_NAME.to_string(),
            ai_monitor_enabled: true,
            sunbeam_auto_enabled: true,
        }
    }
}

impl CatConfig {
    /// Creates a fresh first-install configuration seeded for `today` (`YYYY-MM-DD`).
    ///
    /// Starts with [`INITIAL_FISH_COUNT`] (`12`) and records `last_daily_fish_date = today`
    /// so first-day startup never stacks an immediate `+5` daily bonus to `17`.
    pub fn new_fresh_for_date(today: &str) -> Self {
        let mut cfg = Self::default();
        let trimmed = today.trim();
        if !trimmed.is_empty() {
            cfg.last_daily_fish_date = trimmed.to_string();
        }
        cfg
    }

    fn is_fresh_initial_state(&self) -> bool {
        self.last_daily_fish_date.is_empty()
            && self.fish_count == INITIAL_FISH_COUNT
            && self.discovered_eggs.count() == 0
            && self.unlocked_accessories.is_empty()
            && self
                .unlocked_bed_skins
                .iter()
                .all(|&s| s == CatBedSkin::CloudCushion)
    }
    /// Returns whether an accessory is unlocked (free accessories are always unlocked).
    pub fn is_accessory_unlocked(&self, acc: CatAccessory) -> bool {
        accessory_price(acc) == 0 || self.unlocked_accessories.contains(&acc)
    }

    /// Unlocks a paid accessory if the fish balance is sufficient.
    /// Returns `true` if already unlocked or successfully purchased.
    pub fn try_unlock_accessory(&mut self, acc: CatAccessory) -> bool {
        if self.is_accessory_unlocked(acc) {
            return true;
        }
        let price = accessory_price(acc);
        if self.fish_count < price {
            return false;
        }
        self.fish_count -= price;
        self.unlocked_accessories.insert(acc);
        true
    }

    /// Returns whether a corner cat bed skin is unlocked (`CloudCushion` is always unlocked).
    pub fn is_bed_skin_unlocked(&self, skin: CatBedSkin) -> bool {
        skin.price() == 0 || self.unlocked_bed_skins.contains(&skin)
    }

    /// Unlocks a paid cat bed skin if the fish balance is sufficient.
    /// Returns `true` if already unlocked or successfully purchased.
    pub fn try_unlock_bed_skin(&mut self, skin: CatBedSkin) -> bool {
        if self.is_bed_skin_unlocked(skin) {
            return true;
        }
        let price = skin.price();
        if self.fish_count < price {
            return false;
        }
        self.fish_count -= price;
        self.unlocked_bed_skins.insert(skin);
        true
    }

    /// Discovers an egg idempotently, awarding [`EGG_REWARD_FISH`] (`+3`) on first discovery.
    pub fn discover_egg(&mut self, id: EggId) -> bool {
        self.discovered_eggs
            .discover_with_reward(id, &mut self.fish_count)
    }

    /// Grants the daily cross-day quiet bonus (`+5` fish) if `today_date` differs from
    /// `last_daily_fish_date`. Returns `true` when fish were awarded.
    ///
    /// When called on a brand-new unsaved default config (`last_daily_fish_date` empty
    /// with pristine initial balance/unlocks), seeds `last_daily_fish_date = today_date`
    /// without stacking `+5` on top of [`INITIAL_FISH_COUNT`].
    pub fn apply_daily_fish_bonus(&mut self, today_date: &str) -> bool {
        let trimmed = today_date.trim();
        if trimmed.is_empty() || self.last_daily_fish_date == trimmed {
            return false;
        }
        if self.is_fresh_initial_state() {
            self.last_daily_fish_date = trimmed.to_string();
            return false;
        }
        self.fish_count = self.fish_count.saturating_add(DAILY_FISH_BONUS);
        self.last_daily_fish_date = trimmed.to_string();
        true
    }

    /// Ensures locked accessories/bed skins cannot be equipped by hand-editing the INI file.
    pub fn sanitize_locked_selections(&mut self) {
        self.unlocked_bed_skins.insert(CatBedSkin::CloudCushion);
        if !self.is_accessory_unlocked(self.accessory) {
            self.accessory = CatAccessory::None;
        }
        if !self.is_accessory_unlocked(self.partner_accessory) {
            self.partner_accessory = CatAccessory::None;
        }
        if !self.is_bed_skin_unlocked(self.cat_bed_skin) {
            self.cat_bed_skin = CatBedSkin::CloudCushion;
        }
    }

    /// Parses a v1/v2 `catcursor.ini` document tolerantly.
    ///
    /// - Strips leading UTF-8 BOM if present.
    /// - Skips blank lines, `;`/`#` comments, malformed lines without `=`, and empty keys.
    /// - Never imports `github_token` or any credentials.
    /// - Migrates legacy `cat_box_enabled` / `cat_box_x_ratio` when `cat_bed_*` keys are absent.
    /// - Clamps `scale` to `[0.50, 1.50]` and `cat_bed_x_ratio` to `[0.04, 0.96]`.
    /// - Rejects negative/overflowing fish counts and unknown egg IDs.
    /// - Enforces safe defaults (`auto_big_eggs_enabled = false`, `sound_muted = true`).
    pub fn from_ini(content: &str) -> Self {
        Self::parse_ini_with_stats(content).0
    }

    fn parse_ini_with_stats(content: &str) -> (Self, usize) {
        let mut cfg = Self::default();
        let mut valid_kv_count: usize = 0;
        let mut has_bed_enabled = false;
        let mut legacy_box_enabled: Option<bool> = None;
        let mut has_bed_x_ratio = false;
        let mut legacy_box_x_ratio: Option<f32> = None;
        let mut has_weather_mode = false;
        let mut fallback_micro_weather: Option<WeatherMode> = None;

        let body = content.strip_prefix('\u{feff}').unwrap_or(content);
        for raw_line in body.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            let Some((raw_key, raw_val)) = line.split_once('=') else {
                continue;
            };
            let key = raw_key.trim().to_ascii_lowercase();
            if key.is_empty() {
                continue;
            }
            let val = raw_val.trim();

            match key.as_str() {
                "lang" => {
                    cfg.is_chinese = !val.eq_ignore_ascii_case("en");
                    valid_kv_count += 1;
                }
                "sound" => {
                    if let Some(enabled) = parse_bool(val) {
                        cfg.sound_muted = !enabled;
                        valid_kv_count += 1;
                    }
                }
                "music_vibe_enabled" => {
                    if let Some(b) = parse_bool(val) {
                        cfg.music_vibe_enabled = b;
                        valid_kv_count += 1;
                    }
                }
                "auto_big_eggs_enabled" => {
                    if let Some(b) = parse_bool(val) {
                        cfg.auto_big_eggs_enabled = b;
                        valid_kv_count += 1;
                    }
                }
                "auto_start" => {
                    if let Some(b) = parse_bool(val) {
                        cfg.auto_start = b;
                        valid_kv_count += 1;
                    }
                }
                "keyboard" => {
                    if let Some(b) = parse_bool(val) {
                        cfg.keyboard_enabled = b;
                        valid_kv_count += 1;
                    }
                }
                "ime_avoid" | "ime_avoid_enabled" => {
                    if let Some(b) = parse_bool(val) {
                        cfg.ime_avoid_enabled = b;
                        valid_kv_count += 1;
                    }
                }
                "fatigue" => {
                    if let Some(b) = parse_bool(val) {
                        cfg.fatigue_enabled = b;
                        valid_kv_count += 1;
                    }
                }
                "dual_cat" => {
                    if let Some(b) = parse_bool(val) {
                        cfg.dual_cat_enabled = b;
                        valid_kv_count += 1;
                    }
                }
                "partner_skin" => {
                    if let Ok(ps) = val.parse::<i32>() {
                        cfg.partner_skin = match ps {
                            -1 => None,
                            0 => Some(CatSkin::Siamese),
                            1 => Some(CatSkin::SmokyTabby),
                            _ => cfg.partner_skin,
                        };
                        valid_kv_count += 1;
                    }
                }
                "partner_personality" => {
                    if val.is_empty() || val.eq_ignore_ascii_case("Auto") {
                        cfg.partner_personality = None;
                        valid_kv_count += 1;
                    } else if let Some(p) = parse_personality(val) {
                        cfg.partner_personality = Some(p);
                        valid_kv_count += 1;
                    } else {
                        cfg.partner_personality = None;
                    }
                }
                "partner_accessory" => {
                    if let Some(acc) = parse_accessory(val) {
                        cfg.partner_accessory = acc;
                        valid_kv_count += 1;
                    } else {
                        cfg.partner_accessory = CatAccessory::None;
                    }
                }
                "window_perch" => {
                    if let Some(b) = parse_bool(val) {
                        cfg.window_perch_enabled = b;
                        valid_kv_count += 1;
                    }
                }
                "shoo_enabled" => {
                    if let Some(b) = parse_bool(val) {
                        cfg.shoo_enabled = b;
                        valid_kv_count += 1;
                    }
                }
                "cat_bed_enabled" => {
                    if let Some(b) = parse_bool(val) {
                        cfg.cat_bed_enabled = b;
                        has_bed_enabled = true;
                        valid_kv_count += 1;
                    }
                }
                "cat_box_enabled" => {
                    if let Some(b) = parse_bool(val) {
                        legacy_box_enabled = Some(b);
                        valid_kv_count += 1;
                    }
                }
                "cat_bed_x_ratio" => {
                    if let Some(v) = parse_f32_clamped(val, MIN_CAT_BED_X_RATIO, MAX_CAT_BED_X_RATIO)
                    {
                        cfg.cat_bed_x_ratio = v;
                        has_bed_x_ratio = true;
                        valid_kv_count += 1;
                    }
                }
                "cat_box_x_ratio" => {
                    if let Some(v) = parse_f32_clamped(val, MIN_CAT_BED_X_RATIO, MAX_CAT_BED_X_RATIO)
                    {
                        legacy_box_x_ratio = Some(v);
                        valid_kv_count += 1;
                    }
                }
                "cat_bed_skin" => {
                    if let Some(skin) = CatBedSkin::parse(val) {
                        cfg.cat_bed_skin = skin;
                        valid_kv_count += 1;
                    } else {
                        cfg.cat_bed_skin = CatBedSkin::CloudCushion;
                    }
                }
                "cat_bed_layout" => {
                    if let Some(layout) = CatBedLayout::parse(val) {
                        cfg.cat_bed_layout = layout;
                        valid_kv_count += 1;
                    } else {
                        cfg.cat_bed_layout = CatBedLayout::Auto;
                    }
                }
                "unlocked_bed_skins" => {
                    for part in val.split(',') {
                        if let Some(skin) = CatBedSkin::parse(part.trim()) {
                            cfg.unlocked_bed_skins.insert(skin);
                        }
                    }
                    valid_kv_count += 1;
                }
                "night_glow_mode" => {
                    if let Some(mode) = NightGlowMode::parse(val) {
                        cfg.night_glow_mode = mode;
                        valid_kv_count += 1;
                    } else {
                        cfg.night_glow_mode = NightGlowMode::Auto;
                    }
                }
                "weather_mode" => {
                    if let Some(mode) = WeatherMode::parse(val) {
                        cfg.micro_weather_mode = mode;
                        has_weather_mode = true;
                        valid_kv_count += 1;
                    } else {
                        cfg.micro_weather_mode = WeatherMode::Off;
                        has_weather_mode = true;
                    }
                }
                "micro_weather_mode" => {
                    if let Some(mode) = WeatherMode::parse(val) {
                        fallback_micro_weather = Some(mode);
                        valid_kv_count += 1;
                    }
                }
                "click_through" => {
                    if let Some(b) = parse_bool(val) {
                        cfg.click_through = b;
                        valid_kv_count += 1;
                    }
                }
                "autohide_fullscreen" => {
                    if let Some(b) = parse_bool(val) {
                        cfg.autohide_fullscreen = b;
                        valid_kv_count += 1;
                    }
                }
                "scale" => {
                    if let Some(v) = parse_f32_clamped(val, MIN_SCALE, MAX_SCALE) {
                        cfg.scale = v;
                        valid_kv_count += 1;
                    }
                }
                "follow" => {
                    if let Some(mode) = FollowMode::parse(val) {
                        cfg.follow_mode = mode;
                        valid_kv_count += 1;
                    } else {
                        cfg.follow_mode = FollowMode::YarnChase;
                    }
                }
                "personality" => {
                    if let Some(p) = parse_personality(val) {
                        cfg.personality = p;
                        valid_kv_count += 1;
                    } else {
                        cfg.personality = CatPersonality::Curious;
                    }
                }
                "skin" => {
                    if let Some(rest) = strip_prefix_ignore_ascii_case(val, "custom:") {
                        let name = rest.trim();
                        if !name.is_empty() {
                            cfg.custom_skin_name = Some(name.to_string());
                            valid_kv_count += 1;
                        }
                    } else if val.eq_ignore_ascii_case("darktabby")
                        || val.eq_ignore_ascii_case("smokytabby")
                        || val.eq_ignore_ascii_case("black")
                        || val.eq_ignore_ascii_case("smoke")
                    {
                        cfg.skin = CatSkin::SmokyTabby;
                        cfg.custom_skin_name = None;
                        valid_kv_count += 1;
                    } else if !val.is_empty() {
                        cfg.skin = CatSkin::Siamese;
                        cfg.custom_skin_name = None;
                        valid_kv_count += 1;
                    }
                }
                "accessory" => {
                    if let Some(acc) = parse_accessory(val) {
                        cfg.accessory = acc;
                        valid_kv_count += 1;
                    } else {
                        cfg.accessory = CatAccessory::None;
                    }
                }
                "bones" => {
                    if let Some(b) = parse_bool(val) {
                        cfg.show_bones = b;
                        valid_kv_count += 1;
                    }
                }
                "fish_treats" => {
                    if let Ok(ft) = val.parse::<u32>() {
                        cfg.fish_count = ft;
                        valid_kv_count += 1;
                    }
                }
                "unlocked_accessories" => {
                    for part in val.split(',') {
                        if let Some(acc) = parse_accessory(part.trim()) {
                            if accessory_price(acc) > 0 {
                                cfg.unlocked_accessories.insert(acc);
                            }
                        }
                    }
                    valid_kv_count += 1;
                }
                "last_daily_fish_date" => {
                    cfg.last_daily_fish_date = val.to_string();
                    valid_kv_count += 1;
                }
                "discovered_eggs" => {
                    cfg.discovered_eggs = DiscoveryLog::from_csv(val);
                    valid_kv_count += 1;
                }
                "primary_name" => {
                    cfg.primary_name = sanitize_cat_name(val, DEFAULT_PRIMARY_NAME);
                    valid_kv_count += 1;
                }
                "partner_name" => {
                    cfg.partner_name = sanitize_cat_name(val, DEFAULT_PARTNER_NAME);
                    valid_kv_count += 1;
                }
                "ai_monitor_enabled" => {
                    if let Some(b) = parse_bool(val) {
                        cfg.ai_monitor_enabled = b;
                        valid_kv_count += 1;
                    }
                }
                "sunbeam_auto_enabled" => {
                    if let Some(b) = parse_bool(val) {
                        cfg.sunbeam_auto_enabled = b;
                        valid_kv_count += 1;
                    }
                }
                _ => {}
            }
        }

        // Backward-compatible migration from legacy cardboard box keys.
        if !has_bed_enabled {
            if let Some(enabled) = legacy_box_enabled {
                cfg.cat_bed_enabled = enabled;
            }
        }
        if !has_bed_x_ratio {
            if let Some(ratio) = legacy_box_x_ratio {
                cfg.cat_bed_x_ratio = ratio;
            }
        }
        if !has_weather_mode {
            if let Some(mode) = fallback_micro_weather {
                cfg.micro_weather_mode = mode;
            }
        }

        cfg.sanitize_locked_selections();
        (cfg, valid_kv_count)
    }

    /// Serializes configuration into v1-compatible CRLF `catcursor.ini` text.
    pub fn to_ini(&self) -> String {
        let skin_val = match self.custom_skin_name.as_deref() {
            Some(name) if !name.trim().is_empty() => format!("custom:{}", name.trim()),
            _ => skin_to_ini(self.skin).to_string(),
        };

        let mut unlocked_acc = String::new();
        for acc in CatAccessory::all() {
            if accessory_price(acc) > 0 && self.unlocked_accessories.contains(&acc) {
                if !unlocked_acc.is_empty() {
                    unlocked_acc.push(',');
                }
                unlocked_acc.push_str(accessory_to_ini(acc));
            }
        }

        let mut unlocked_beds = String::new();
        for bed in CatBedSkin::ALL {
            if bed == CatBedSkin::CloudCushion || self.unlocked_bed_skins.contains(&bed) {
                if !unlocked_beds.is_empty() {
                    unlocked_beds.push(',');
                }
                unlocked_beds.push_str(bed.as_str());
            }
        }

        let partner_skin_val: i32 = match self.partner_skin {
            None => -1,
            Some(CatSkin::Siamese) => 0,
            Some(CatSkin::SmokyTabby) => 1,
        };
        let partner_personality_val = match self.partner_personality {
            None => "Auto",
            Some(p) => personality_to_ini(p),
        };
        let scale = sanitize_f32(self.scale, DEFAULT_SCALE, MIN_SCALE, MAX_SCALE);
        let bed_ratio = sanitize_f32(
            self.cat_bed_x_ratio,
            DEFAULT_CAT_BED_X_RATIO,
            MIN_CAT_BED_X_RATIO,
            MAX_CAT_BED_X_RATIO,
        );
        let primary_name = sanitize_cat_name(&self.primary_name, DEFAULT_PRIMARY_NAME);
        let partner_name = sanitize_cat_name(&self.partner_name, DEFAULT_PARTNER_NAME);

        format!(
            "skin={skin}\r\n\
scale={scale:.2}\r\n\
follow={follow}\r\n\
personality={personality}\r\n\
accessory={accessory}\r\n\
sound={sound}\r\n\
music_vibe_enabled={music_vibe}\r\n\
auto_big_eggs_enabled={auto_big_eggs}\r\n\
keyboard={keyboard}\r\n\
ime_avoid={ime_avoid}\r\n\
fatigue={fatigue}\r\n\
dual_cat={dual_cat}\r\n\
partner_skin={partner_skin}\r\n\
partner_personality={partner_personality}\r\n\
partner_accessory={partner_accessory}\r\n\
window_perch={window_perch}\r\n\
shoo_enabled={shoo_enabled}\r\n\
cat_bed_enabled={cat_bed_enabled}\r\n\
cat_bed_x_ratio={bed_ratio:.3}\r\n\
cat_bed_skin={cat_bed_skin}\r\n\
cat_bed_layout={cat_bed_layout}\r\n\
unlocked_bed_skins={unlocked_beds}\r\n\
night_glow_mode={night_glow}\r\n\
weather_mode={weather}\r\n\
click_through={click_through}\r\n\
autohide_fullscreen={autohide}\r\n\
bones={bones}\r\n\
lang={lang}\r\n\
fish_treats={fish}\r\n\
unlocked_accessories={unlocked_acc}\r\n\
discovered_eggs={eggs}\r\n\
last_daily_fish_date={last_date}\r\n\
auto_start={auto_start}\r\n\
primary_name={primary_name}\r\n\
partner_name={partner_name}\r\n\
ai_monitor_enabled={ai_monitor_enabled}\r\n\
sunbeam_auto_enabled={sunbeam_auto_enabled}\r\n",
            skin = skin_val,
            scale = scale,
            follow = self.follow_mode.as_str(),
            personality = personality_to_ini(self.personality),
            accessory = accessory_to_ini(self.accessory),
            sound = bool_flag(!self.sound_muted),
            music_vibe = bool_flag(self.music_vibe_enabled),
            auto_big_eggs = bool_flag(self.auto_big_eggs_enabled),
            keyboard = bool_flag(self.keyboard_enabled),
            ime_avoid = bool_flag(self.ime_avoid_enabled),
            fatigue = bool_flag(self.fatigue_enabled),
            dual_cat = bool_flag(self.dual_cat_enabled),
            partner_skin = partner_skin_val,
            partner_personality = partner_personality_val,
            partner_accessory = accessory_to_ini(self.partner_accessory),
            window_perch = bool_flag(self.window_perch_enabled),
            shoo_enabled = bool_flag(self.shoo_enabled),
            cat_bed_enabled = bool_flag(self.cat_bed_enabled),
            bed_ratio = bed_ratio,
            cat_bed_skin = self.cat_bed_skin.as_str(),
            cat_bed_layout = self.cat_bed_layout.as_str(),
            unlocked_beds = unlocked_beds,
            night_glow = self.night_glow_mode.as_str(),
            weather = self.micro_weather_mode.as_str(),
            click_through = bool_flag(self.click_through),
            autohide = bool_flag(self.autohide_fullscreen),
            bones = bool_flag(self.show_bones),
            lang = if self.is_chinese { "zh" } else { "en" },
            fish = self.fish_count,
            unlocked_acc = unlocked_acc,
            eggs = self.discovered_eggs.to_csv(),
            last_date = self.last_daily_fish_date,
            auto_start = bool_flag(self.auto_start),
            primary_name = primary_name,
            partner_name = partner_name,
            ai_monitor_enabled = bool_flag(self.ai_monitor_enabled),
            sunbeam_auto_enabled = bool_flag(self.sunbeam_auto_enabled),
        )
    }

    /// Loads configuration distinguishing first-run absence (`NotFound`) from unreadable,
    /// empty, or corrupted files (`Corrupted`), so callers never overwrite damaged user
    /// files with defaults.
    pub fn load_checked(path: &Path) -> ConfigLoadOutcome {
        match fs::read_to_string(path) {
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                ConfigLoadOutcome::NotFound(Self::default())
            }
            Err(err) => ConfigLoadOutcome::Corrupted {
                fallback: Self::default(),
                error: err.to_string(),
            },
            Ok(content) => {
                let stripped = content.strip_prefix('\u{feff}').unwrap_or(&content);
                if stripped.trim().is_empty() {
                    return ConfigLoadOutcome::Corrupted {
                        fallback: Self::default(),
                        error: "configuration file is empty".to_string(),
                    };
                }
                let (cfg, valid_kv_count) = Self::parse_ini_with_stats(&content);
                if valid_kv_count == 0 {
                    ConfigLoadOutcome::Corrupted {
                        fallback: Self::default(),
                        error: "configuration file contains no valid key-value entries".to_string(),
                    }
                } else {
                    ConfigLoadOutcome::Loaded(cfg)
                }
            }
        }
    }

    /// Loads and parses configuration from a file path.
    pub fn load_from_path(path: impl AsRef<Path>) -> io::Result<Self> {
        let content = fs::read_to_string(path)?;
        Ok(Self::from_ini(&content))
    }

    /// Atomically saves configuration (UTF-8 without BOM) via a sibling temporary file,
    /// `sync_all()`, and atomic rename to prevent truncation on crash or power loss.
    pub fn save_atomic(&self, path: impl AsRef<Path>) -> io::Result<()> {
        let target = path.as_ref();
        let parent = target.parent();
        if let Some(dir) = parent {
            if !dir.as_os_str().is_empty() {
                fs::create_dir_all(dir)?;
            }
        }

        let seq = TMP_SAVE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let file_name = target
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("catcursor.ini");
        let tmp_name = format!(".{}.{}.{}.tmp", file_name, std::process::id(), seq);
        let tmp_path = match parent {
            Some(dir) if !dir.as_os_str().is_empty() => dir.join(tmp_name),
            _ => Path::new(&tmp_name).to_path_buf(),
        };

        let content = self.to_ini();
        let write_result = (|| -> io::Result<()> {
            let mut file = File::create(&tmp_path)?;
            file.write_all(content.as_bytes())?;
            file.flush()?;
            file.sync_all()?;
            Ok(())
        })();

        if let Err(err) = write_result {
            let _ = fs::remove_file(&tmp_path);
            return Err(err);
        }

        if let Err(err) = fs::rename(&tmp_path, target) {
            let _ = fs::remove_file(&tmp_path);
            return Err(err);
        }

        Ok(())
    }
}

#[inline]
const fn bool_flag(b: bool) -> &'static str {
    if b {
        "1"
    } else {
        "0"
    }
}

fn parse_bool(val: &str) -> Option<bool> {
    if val == "1"
        || val.eq_ignore_ascii_case("true")
        || val.eq_ignore_ascii_case("yes")
        || val.eq_ignore_ascii_case("on")
    {
        Some(true)
    } else if val == "0"
        || val.eq_ignore_ascii_case("false")
        || val.eq_ignore_ascii_case("no")
        || val.eq_ignore_ascii_case("off")
    {
        Some(false)
    } else {
        None
    }
}

fn parse_f32_clamped(val: &str, min: f32, max: f32) -> Option<f32> {
    let parsed = val.parse::<f32>().ok()?;
    if !parsed.is_finite() {
        return None;
    }
    Some(parsed.clamp(min, max))
}

fn sanitize_f32(val: f32, fallback: f32, min: f32, max: f32) -> f32 {
    if val.is_finite() {
        val.clamp(min, max)
    } else {
        fallback
    }
}

fn strip_prefix_ignore_ascii_case<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let bytes = s.as_bytes();
    let pbytes = prefix.as_bytes();
    if bytes.len() >= pbytes.len() && bytes[..pbytes.len()].eq_ignore_ascii_case(pbytes) {
        Some(&s[pbytes.len()..])
    } else {
        None
    }
}

const fn skin_to_ini(skin: CatSkin) -> &'static str {
    match skin {
        CatSkin::Siamese => "siamese",
        CatSkin::SmokyTabby => "darktabby",
    }
}

const fn personality_to_ini(p: CatPersonality) -> &'static str {
    match p {
        CatPersonality::Curious => "Curious",
        CatPersonality::Tsundere => "Aloof",
        CatPersonality::Clingy => "Clingy",
        CatPersonality::Lazy => "Lazy",
        CatPersonality::Playful => "Chaotic",
    }
}

fn parse_personality(val: &str) -> Option<CatPersonality> {
    if val.eq_ignore_ascii_case("Aloof") || val.eq_ignore_ascii_case("Tsundere") {
        Some(CatPersonality::Tsundere)
    } else if val.eq_ignore_ascii_case("Clingy") {
        Some(CatPersonality::Clingy)
    } else if val.eq_ignore_ascii_case("Lazy") {
        Some(CatPersonality::Lazy)
    } else if val.eq_ignore_ascii_case("Chaotic") || val.eq_ignore_ascii_case("Playful") {
        Some(CatPersonality::Playful)
    } else if val.eq_ignore_ascii_case("Curious") {
        Some(CatPersonality::Curious)
    } else {
        None
    }
}

const fn accessory_to_ini(acc: CatAccessory) -> &'static str {
    match acc {
        CatAccessory::None => "None",
        CatAccessory::BellCollar => "BellCollar",
        CatAccessory::Scarf => "Scarf",
        CatAccessory::Sunglasses => "Sunglasses",
        CatAccessory::PinkBow => "PinkBow",
        CatAccessory::Tangerine => "Tangerine",
        CatAccessory::Crown => "Crown",
        CatAccessory::Headphones => "Headphones",
        CatAccessory::Glasses => "Glasses",
        CatAccessory::Beret => "Beret",
        CatAccessory::Hairclip => "Hairclip",
    }
}

fn parse_accessory(val: &str) -> Option<CatAccessory> {
    if val.eq_ignore_ascii_case("BellCollar") {
        Some(CatAccessory::BellCollar)
    } else if val.eq_ignore_ascii_case("Scarf") {
        Some(CatAccessory::Scarf)
    } else if val.eq_ignore_ascii_case("Sunglasses") {
        Some(CatAccessory::Sunglasses)
    } else if val.eq_ignore_ascii_case("PinkBow") {
        Some(CatAccessory::PinkBow)
    } else if val.eq_ignore_ascii_case("Tangerine") {
        Some(CatAccessory::Tangerine)
    } else if val.eq_ignore_ascii_case("Crown") {
        Some(CatAccessory::Crown)
    } else if val.eq_ignore_ascii_case("Headphones") {
        Some(CatAccessory::Headphones)
    } else if val.eq_ignore_ascii_case("Glasses") {
        Some(CatAccessory::Glasses)
    } else if val.eq_ignore_ascii_case("Beret") {
        Some(CatAccessory::Beret)
    } else if val.eq_ignore_ascii_case("Hairclip") {
        Some(CatAccessory::Hairclip)
    } else if val.eq_ignore_ascii_case("None") {
        Some(CatAccessory::None)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXPECTED_V1_EGG_IDS: [&str; 16] = [
        "WindowMagnet",
        "WindowPopUp",
        "LiquidPancake",
        "PaperGameOver",
        "FlingBite",
        "PortalHop",
        "TreatLick",
        "LaserHunt",
        "CatBoxPlay",
        "EdgePeekaboo",
        "YarnBallSoccer",
        "MidnightCompanion",
        "ClipboardCourier",
        "GlassBoop",
        "FishTugOfWar",
        "SpiderRighting",
    ];

    const EXPECTED_V2_EGG_IDS: [&str; 20] = [
        "WindowMagnet",
        "WindowPopUp",
        "LiquidPancake",
        "PaperGameOver",
        "FlingBite",
        "PortalHop",
        "TreatLick",
        "LaserHunt",
        "CatBoxPlay",
        "EdgePeekaboo",
        "YarnBallSoccer",
        "MidnightCompanion",
        "ClipboardCourier",
        "GlassBoop",
        "FishTugOfWar",
        "SpiderRighting",
        "ButtWigglePounce",
        "SunbeamNap",
        "FocusBuddy",
        "AiCoPilot",
    ];

    #[test]
    fn egg_id_all_matches_exact_20_ids_and_preserves_16_v1_ids() {
        assert_eq!(EggId::ALL.len(), 20);
        assert_eq!(EggId::TOTAL, 20);

        // First 16 IDs and discriminants must remain 1:1 identical to v1.
        for (idx, &v1_id) in EXPECTED_V1_EGG_IDS.iter().enumerate() {
            let egg = EggId::ALL[idx];
            assert_eq!(egg as usize, idx);
            assert_eq!(egg.as_str(), v1_id);
            assert_eq!(egg.id(), v1_id);
        }

        let mut seen = HashSet::new();
        for (idx, &id) in EggId::ALL.iter().enumerate() {
            assert_eq!(id as usize, idx);
            assert_eq!(id.as_str(), EXPECTED_V2_EGG_IDS[idx]);
            assert_eq!(id.id(), EXPECTED_V2_EGG_IDS[idx]);
            assert!(seen.insert(id));
            assert_eq!(EggId::from_str(id.as_str()), Some(id));
            assert_eq!(EggId::from_id(id.id()), Some(id));
            assert_eq!(id.as_str().parse::<EggId>(), Ok(id));
            assert!(!id.title_zh().is_empty());
            assert!(!id.title_en().is_empty());
            assert!(!id.comment_zh().is_empty());
            assert!(!id.comment_en().is_empty());
            assert!(!id.hint_zh().is_empty());
            assert!(!id.hint_en().is_empty());
            assert!(!id.emoji().is_empty());
            let meta = id.meta();
            assert_eq!(meta.id, id);
            assert_eq!(meta.key, id.as_str());
            assert_eq!(meta.title_zh, id.title_zh());
            assert_eq!(meta.title_en, id.title_en());
            assert_eq!(meta.comment_zh, id.comment_zh());
            assert_eq!(meta.comment_en, id.comment_en());
            assert_eq!(meta.hint_zh, id.hint_zh());
            assert_eq!(meta.hint_en, id.hint_en());
            assert_eq!(meta.emoji, id.emoji());
        }

        // Reject case mismatches and non-existent legacy guesses.
        assert_eq!(EggId::from_str("windowmagnet"), None);
        assert_eq!(EggId::from_id("buttwigglepounce"), None);
        assert_eq!(EggId::from_str("LiquidMelt"), None);
        assert_eq!(EggId::from_str("UnknownEgg"), None);
        assert_eq!(EggId::from_str(""), None);
    }

    #[test]
    fn discovery_log_dedup_csv_roundtrip_and_idempotent_reward() {
        let mut cfg = CatConfig::default();
        assert_eq!(cfg.fish_count, INITIAL_FISH_COUNT);
        assert_eq!(cfg.discovered_eggs.count(), 0);
        assert_eq!(cfg.discovered_eggs.total(), 20);

        // First discovery grants +3 fish; repeat discovery is a no-op.
        assert!(cfg.discover_egg(EggId::WindowMagnet));
        assert_eq!(cfg.fish_count, INITIAL_FISH_COUNT + 3);
        assert!(cfg.discovered_eggs.is_discovered(EggId::WindowMagnet));
        assert!(!cfg.discover_egg(EggId::WindowMagnet));
        assert_eq!(cfg.fish_count, INITIAL_FISH_COUNT + 3);
        assert_eq!(cfg.discovered_eggs.count(), 1);

        // Direct DiscoveryLog deduplication across all 20 eggs (verifies u32 bitmask 0..=19).
        let mut log = DiscoveryLog::new();
        for &id in &EggId::ALL {
            assert!(log.discover(id));
            assert!(!log.discover(id));
        }
        assert_eq!(log.count(), 20);
        assert_eq!(log.total(), 20);
        let csv = log.to_csv();
        assert_eq!(csv, EXPECTED_V2_EGG_IDS.join(","));

        // Unknown IDs, duplicates, and whitespace are safely ignored.
        let parsed = DiscoveryLog::from_csv(
            " AiCoPilot , SpiderRighting , UnknownEgg , , WindowMagnet , SpiderRighting , windowmagnet ",
        );
        assert_eq!(parsed.count(), 3);
        assert_eq!(parsed.to_csv(), "WindowMagnet,SpiderRighting,AiCoPilot");
        assert_eq!(DiscoveryLog::from_csv(&csv), log);
    }

    #[test]
    fn defaults_enforce_muted_and_no_auto_big_eggs() {
        let cfg = CatConfig::default();
        assert!(cfg.sound_muted);
        assert!(!cfg.auto_big_eggs_enabled);
        assert!(cfg.music_vibe_enabled);
        assert!(cfg.cat_bed_enabled);
        assert_eq!(cfg.cat_bed_skin, CatBedSkin::CloudCushion);
        assert_eq!(cfg.cat_bed_layout, CatBedLayout::Auto);
        assert!((cfg.cat_bed_x_ratio - DEFAULT_CAT_BED_X_RATIO).abs() < 1e-6);
        assert_eq!(cfg.micro_weather_mode, WeatherMode::Off);
        assert_eq!(cfg.night_glow_mode, NightGlowMode::Auto);
        assert_eq!(cfg.fish_count, 12);
        assert_eq!(cfg.primary_name, DEFAULT_PRIMARY_NAME);
        assert_eq!(cfg.partner_name, DEFAULT_PARTNER_NAME);
        assert!(cfg.ai_monitor_enabled);
        assert!(cfg.sunbeam_auto_enabled);
        assert_eq!(accessory_price(CatAccessory::Glasses), 8);
        assert_eq!(accessory_price(CatAccessory::Beret), 12);
        assert_eq!(accessory_price(CatAccessory::Hairclip), 10);
        assert!(cfg.is_bed_skin_unlocked(CatBedSkin::CloudCushion));
        assert!(!cfg.is_bed_skin_unlocked(CatBedSkin::CatTree));
        assert!(!cfg.is_accessory_unlocked(CatAccessory::Crown));
        assert!(!cfg.is_accessory_unlocked(CatAccessory::Glasses));
        assert!(!cfg.is_accessory_unlocked(CatAccessory::Beret));
        assert!(!cfg.is_accessory_unlocked(CatAccessory::Hairclip));
    }

    #[test]
    fn legacy_cat_box_keys_migrate_cleanly_without_overriding_new_keys() {
        let legacy_only = "cat_box_enabled=0\r\ncat_box_x_ratio=0.123\r\n";
        let migrated = CatConfig::from_ini(legacy_only);
        assert!(!migrated.cat_bed_enabled);
        assert!((migrated.cat_bed_x_ratio - 0.123).abs() < 1e-5);

        let both = "cat_box_enabled=0\r\ncat_bed_enabled=1\r\ncat_box_x_ratio=0.200\r\ncat_bed_x_ratio=0.750\r\n";
        let kept_new = CatConfig::from_ini(both);
        assert!(kept_new.cat_bed_enabled);
        assert!((kept_new.cat_bed_x_ratio - 0.750).abs() < 1e-5);

        let clamped_legacy = CatConfig::from_ini("cat_box_x_ratio=1.99\r\n");
        assert!((clamped_legacy.cat_bed_x_ratio - MAX_CAT_BED_X_RATIO).abs() < 1e-6);
    }

    #[test]
    fn malformed_ini_is_resilient_and_clamps_out_of_range_values() {
        let messy = "\u{feff}# header comment\r\n\
; semicolon comment\r\n\
\r\n\
broken_line_without_equals\r\n\
=empty_key\r\n\
unknown_key=whatever\r\n\
sound=not_a_bool\r\n\
auto_big_eggs_enabled=maybe\r\n\
fish_treats=-42\r\n\
scale=9.99\r\n\
cat_bed_x_ratio=-0.50\r\n\
accessory=Crown\r\n\
partner_accessory=Headphones\r\n\
cat_bed_skin=CatTree\r\n\
discovered_eggs=Bogus,TreatLick,,TreatLick\r\n";

        let cfg = CatConfig::from_ini(messy);
        assert!(cfg.sound_muted);
        assert!(!cfg.auto_big_eggs_enabled);
        assert_eq!(cfg.fish_count, INITIAL_FISH_COUNT);
        assert!((cfg.scale - MAX_SCALE).abs() < 1e-6);
        assert!((cfg.cat_bed_x_ratio - MIN_CAT_BED_X_RATIO).abs() < 1e-6);
        // Locked items hand-edited into INI must fall back safely.
        assert_eq!(cfg.accessory, CatAccessory::None);
        assert_eq!(cfg.partner_accessory, CatAccessory::None);
        assert_eq!(cfg.cat_bed_skin, CatBedSkin::CloudCushion);
        assert_eq!(cfg.discovered_eggs.count(), 1);
        assert!(cfg.discovered_eggs.is_discovered(EggId::TreatLick));

        // NaN / Inf strings must leave defaults untouched.
        let nan_cfg = CatConfig::from_ini("scale=NaN\ncat_bed_x_ratio=inf\nfish_treats=999999999999\n");
        assert!((nan_cfg.scale - DEFAULT_SCALE).abs() < 1e-6);
        assert!((nan_cfg.cat_bed_x_ratio - DEFAULT_CAT_BED_X_RATIO).abs() < 1e-6);
        assert_eq!(nan_cfg.fish_count, INITIAL_FISH_COUNT);
    }

    #[test]
    fn v1_ini_round_trip_preserves_all_fields() {
        let v1_ini = "\
skin=siamese\r\n\
scale=1.25\r\n\
follow=InstantLock\r\n\
personality=Curious\r\n\
accessory=Crown\r\n\
sound=0\r\n\
music_vibe_enabled=1\r\n\
auto_big_eggs_enabled=0\r\n\
keyboard=1\r\n\
fatigue=1\r\n\
dual_cat=0\r\n\
partner_skin=-1\r\n\
partner_personality=Auto\r\n\
partner_accessory=None\r\n\
window_perch=1\r\n\
shoo_enabled=1\r\n\
cat_bed_enabled=0\r\n\
cat_bed_x_ratio=0.899\r\n\
cat_bed_skin=CatTree\r\n\
cat_bed_layout=auto\r\n\
unlocked_bed_skins=CloudCushion,WoodTent,FruitJelly,CatTree\r\n\
night_glow_mode=auto\r\n\
weather_mode=off\r\n\
click_through=0\r\n\
autohide_fullscreen=1\r\n\
bones=0\r\n\
lang=zh\r\n\
fish_treats=295\r\n\
unlocked_accessories=Crown,Headphones\r\n\
discovered_eggs=WindowMagnet,WindowPopUp,LiquidPancake,PaperGameOver,FlingBite,PortalHop,TreatLick,LaserHunt,CatBoxPlay,EdgePeekaboo,MidnightCompanion,ClipboardCourier,GlassBoop,FishTugOfWar,SpiderRighting\r\n\
last_daily_fish_date=2026-12-30\r\n";

        let cfg = CatConfig::from_ini(v1_ini);
        assert_eq!(cfg.skin, CatSkin::Siamese);
        assert!((cfg.scale - 1.25).abs() < 1e-6);
        assert_eq!(cfg.follow_mode, FollowMode::InstantLock);
        assert_eq!(cfg.personality, CatPersonality::Curious);
        assert_eq!(cfg.accessory, CatAccessory::Crown);
        assert!(cfg.sound_muted);
        assert!(cfg.music_vibe_enabled);
        assert!(!cfg.auto_big_eggs_enabled);
        assert!(!cfg.dual_cat_enabled);
        assert_eq!(cfg.partner_skin, None);
        assert_eq!(cfg.partner_personality, None);
        assert!(!cfg.cat_bed_enabled);
        assert!((cfg.cat_bed_x_ratio - 0.899).abs() < 1e-5);
        assert_eq!(cfg.cat_bed_skin, CatBedSkin::CatTree);
        assert_eq!(cfg.cat_bed_layout, CatBedLayout::Auto);
        assert_eq!(cfg.fish_count, 295);
        assert_eq!(cfg.discovered_eggs.count(), 15);
        assert!(!cfg.discovered_eggs.is_discovered(EggId::YarnBallSoccer));
        assert_eq!(cfg.last_daily_fish_date, "2026-12-30");

        let serialized = cfg.to_ini();
        let reparsed = CatConfig::from_ini(&serialized);
        assert_eq!(reparsed, cfg);
    }

    #[test]
    fn personality_skin_and_custom_skin_mapping_round_trip() {
        let ini = "skin=custom:Mica Cat\npersonality=Aloof\npartner_skin=1\npartner_personality=Chaotic\n";
        let cfg = CatConfig::from_ini(ini);
        assert_eq!(cfg.custom_skin_name.as_deref(), Some("Mica Cat"));
        assert_eq!(cfg.personality, CatPersonality::Tsundere);
        assert_eq!(cfg.partner_skin, Some(CatSkin::SmokyTabby));
        assert_eq!(cfg.partner_personality, Some(CatPersonality::Playful));

        let out = cfg.to_ini();
        assert!(out.contains("skin=custom:Mica Cat\r\n"));
        assert!(out.contains("personality=Aloof\r\n"));
        assert!(out.contains("partner_skin=1\r\n"));
        assert!(out.contains("partner_personality=Chaotic\r\n"));

        let legacy_dark = CatConfig::from_ini("skin=smoke\n");
        assert_eq!(legacy_dark.skin, CatSkin::SmokyTabby);
        assert!(legacy_dark.to_ini().contains("skin=darktabby\r\n"));
    }

    #[test]
    fn unlock_helpers_and_daily_bonus_work_accurately() {
        let mut cfg = CatConfig::default();
        assert!(!cfg.try_unlock_accessory(CatAccessory::Crown)); // costs 15, balance 12
        assert_eq!(cfg.fish_count, 12);
        assert!(cfg.try_unlock_accessory(CatAccessory::Tangerine)); // costs 8
        assert_eq!(cfg.fish_count, 4);
        assert!(cfg.try_unlock_accessory(CatAccessory::Tangerine)); // idempotent
        assert_eq!(cfg.fish_count, 4);

        assert!(!cfg.try_unlock_bed_skin(CatBedSkin::WoodTent)); // costs 10, balance 4
        assert!(cfg.apply_daily_fish_bonus("2026-12-30"));
        assert_eq!(cfg.fish_count, 9);
        assert!(!cfg.apply_daily_fish_bonus("2026-12-30")); // same day no-op
        assert!(cfg.apply_daily_fish_bonus("2026-12-31"));
        assert_eq!(cfg.fish_count, 14);
        assert!(cfg.try_unlock_bed_skin(CatBedSkin::WoodTent)); // costs 10
        assert_eq!(cfg.fish_count, 4);
    }

    #[test]
    fn save_atomic_overwrites_cleanly_without_leftover_tmp_files() {
        let dir = std::env::temp_dir().join(format!(
            "cat_core_persistence_test_{}",
            std::process::id()
        ));
        let path = dir.join("catcursor.ini");

        let mut cfg = CatConfig::default();
        cfg.fish_count = 88;
        cfg.sound_muted = false;
        cfg.auto_start = true;
        cfg.discover_egg(EggId::GlassBoop);
        cfg.discover_egg(EggId::FishTugOfWar);
        cfg.save_atomic(&path).expect("first atomic save failed");

        cfg.fish_count = 123;
        cfg.auto_big_eggs_enabled = true;
        cfg.save_atomic(&path).expect("second atomic save failed");

        let loaded = CatConfig::load_from_path(&path).expect("load_from_path failed");
        assert_eq!(loaded, cfg);

        let entries: Vec<_> = fs::read_dir(&dir)
            .expect("read_dir failed")
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, vec!["catcursor.ini".to_string()]);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_checked_distinguishes_not_found_corrupted_and_loaded_without_github_token() {
        let dir = std::env::temp_dir().join(format!(
            "cat_core_load_checked_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create_dir_all failed");

        // 1. Missing file -> NotFound
        let missing = dir.join("missing.ini");
        assert!(matches!(
            CatConfig::load_checked(&missing),
            ConfigLoadOutcome::NotFound(_)
        ));

        // 2. Empty file -> Corrupted (must not silently overwrite with defaults)
        let empty = dir.join("empty.ini");
        fs::write(&empty, "").expect("write empty");
        assert!(matches!(
            CatConfig::load_checked(&empty),
            ConfigLoadOutcome::Corrupted { .. }
        ));

        // 3. Garbage / no valid key-value pairs -> Corrupted
        let garbage = dir.join("garbage.ini");
        fs::write(&garbage, "not an ini file\ngithub_token=ghp_secret_123456\nscale=NaN\n")
            .expect("write garbage");
        assert!(matches!(
            CatConfig::load_checked(&garbage),
            ConfigLoadOutcome::Corrupted { .. }
        ));

        // 4. Valid file containing legacy github_token -> Loaded, and token is stripped on save!
        let valid = dir.join("valid.ini");
        fs::write(
            &valid,
            "skin=siamese\r\nfish_treats=42\r\ngithub_token=ghp_super_secret\r\n",
        )
        .expect("write valid");
        match CatConfig::load_checked(&valid) {
            ConfigLoadOutcome::Loaded(cfg) => {
                assert_eq!(cfg.fish_count, 42);
                let out = cfg.to_ini();
                assert!(!out.contains("github_token"));
                assert!(!out.contains("ghp_super_secret"));
            }
            other => panic!("expected Loaded, got {other:?}"),
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn first_install_fish_does_not_stack_daily_bonus_on_day_one() {
        // Explicit new_fresh_for_date seeds today's date with 12 fish.
        let mut fresh = CatConfig::new_fresh_for_date("2026-12-30");
        assert_eq!(fresh.fish_count, INITIAL_FISH_COUNT);
        assert_eq!(fresh.last_daily_fish_date, "2026-12-30");
        assert!(!fresh.apply_daily_fish_bonus("2026-12-30"));
        assert_eq!(fresh.fish_count, INITIAL_FISH_COUNT);
        // Next calendar day awards +5 -> 17.
        assert!(fresh.apply_daily_fish_bonus("2026-12-31"));
        assert_eq!(fresh.fish_count, INITIAL_FISH_COUNT + DAILY_FISH_BONUS);

        // Even raw default() without date does not stack +5 on initial unsaved day.
        let mut raw_default = CatConfig::default();
        assert!(!raw_default.apply_daily_fish_bonus("2026-12-30"));
        assert_eq!(raw_default.fish_count, INITIAL_FISH_COUNT);
        assert_eq!(raw_default.last_daily_fish_date, "2026-12-30");
        assert!(raw_default.apply_daily_fish_bonus("2026-12-31"));
        assert_eq!(raw_default.fish_count, INITIAL_FISH_COUNT + DAILY_FISH_BONUS);
    }

    #[test]
    fn legacy_v1_ini_with_344_fish_and_15_eggs_loads_compatibly_with_v2_defaults() {
        let legacy_v1_ini = "\
skin=siamese\r\n\
scale=1.25\r\n\
follow=InstantLock\r\n\
personality=Curious\r\n\
accessory=Tangerine\r\n\
sound=0\r\n\
music_vibe_enabled=1\r\n\
auto_big_eggs_enabled=0\r\n\
keyboard=1\r\n\
fatigue=1\r\n\
dual_cat=0\r\n\
partner_skin=-1\r\n\
partner_personality=Auto\r\n\
partner_accessory=None\r\n\
window_perch=1\r\n\
shoo_enabled=1\r\n\
cat_bed_enabled=0\r\n\
cat_bed_x_ratio=0.899\r\n\
cat_bed_skin=CatTree\r\n\
cat_bed_layout=auto\r\n\
unlocked_bed_skins=CloudCushion,WoodTent,FruitJelly,CatTree\r\n\
night_glow_mode=auto\r\n\
weather_mode=off\r\n\
click_through=0\r\n\
autohide_fullscreen=1\r\n\
bones=0\r\n\
lang=zh\r\n\
fish_treats=344\r\n\
unlocked_accessories=Tangerine,Crown,Headphones\r\n\
discovered_eggs=WindowMagnet,WindowPopUp,LiquidPancake,PaperGameOver,FlingBite,PortalHop,TreatLick,LaserHunt,CatBoxPlay,EdgePeekaboo,MidnightCompanion,ClipboardCourier,GlassBoop,FishTugOfWar,SpiderRighting\r\n\
last_daily_fish_date=2026-12-30\r\n";

        let dir = std::env::temp_dir().join(format!(
            "cat_core_legacy_v1_compat_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create_dir_all failed");
        let path = dir.join("catcursor.ini");
        fs::write(&path, legacy_v1_ini).expect("write legacy v1 ini");

        let mut cfg = match CatConfig::load_checked(&path) {
            ConfigLoadOutcome::Loaded(loaded) => loaded,
            other => panic!("expected Loaded for legacy v1 ini, got {other:?}"),
        };
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(cfg.fish_count, 344);
        assert_eq!(cfg.discovered_eggs.count(), 15);
        assert_eq!(cfg.discovered_eggs.total(), 20);
        assert!(!cfg.discovered_eggs.is_discovered(EggId::YarnBallSoccer));
        assert!(!cfg.discovered_eggs.is_discovered(EggId::ButtWigglePounce));
        assert!(!cfg.discovered_eggs.is_discovered(EggId::SunbeamNap));
        assert!(!cfg.discovered_eggs.is_discovered(EggId::FocusBuddy));
        assert!(!cfg.discovered_eggs.is_discovered(EggId::AiCoPilot));
        assert_eq!(cfg.primary_name, "旺仔");
        assert_eq!(cfg.partner_name, "十四");
        assert!(cfg.ai_monitor_enabled);
        assert!(cfg.sunbeam_auto_enabled);
        assert_eq!(cfg.accessory, CatAccessory::Tangerine);

        // Discovering a new 2.0 egg seamlessly adds +3 fish and increments to 16/20.
        assert!(cfg.discover_egg(EggId::SunbeamNap));
        assert_eq!(cfg.discovered_eggs.count(), 16);
        assert_eq!(cfg.fish_count, 347);
    }

    #[test]
    fn sanitize_cat_name_and_v2_fields_round_trip() {
        assert!(PRESET_CAT_NAMES.contains(&DEFAULT_PRIMARY_NAME));
        assert!(PRESET_CAT_NAMES.contains(&DEFAULT_PARTNER_NAME));
        assert_eq!(PRESET_CAT_NAMES.len(), 10);

        assert_eq!(sanitize_cat_name("  团子  ", "旺仔"), "团子");
        assert_eq!(sanitize_cat_name("旺仔\r\n十四\t", "兜底"), "旺仔十四");
        assert_eq!(sanitize_cat_name("   \r\n\t\0  ", "十四"), "十四");
        assert_eq!(sanitize_cat_name("", "旺仔"), "旺仔");

        // Truncates cleanly to 16 chars on multi-byte UTF-8 boundaries.
        let long_zh = "一二三四五六七八九十十一十二十三十四十五";
        let truncated = sanitize_cat_name(long_zh, "旺仔");
        assert_eq!(truncated.chars().count(), 16);
        assert_eq!(truncated, "一二三四五六七八九十十一十二十三");

        // Trailing spaces exposed by truncation are also trimmed.
        assert_eq!(
            sanitize_cat_name("123456789012345   extra", "旺仔"),
            "123456789012345"
        );

        let mut cfg = CatConfig::default();
        cfg.fish_count = 100;
        cfg.primary_name = "  年糕\n注入=1  ".to_string();
        cfg.partner_name = "   ".to_string();
        cfg.ai_monitor_enabled = false;
        cfg.sunbeam_auto_enabled = false;
        assert!(cfg.try_unlock_accessory(CatAccessory::Glasses));
        assert!(cfg.try_unlock_accessory(CatAccessory::Beret));
        assert!(cfg.try_unlock_accessory(CatAccessory::Hairclip));
        assert_eq!(cfg.fish_count, 100 - 8 - 12 - 10);
        cfg.accessory = CatAccessory::Glasses;
        cfg.partner_accessory = CatAccessory::Beret;
        cfg.discover_egg(EggId::ButtWigglePounce);
        cfg.discover_egg(EggId::FocusBuddy);
        cfg.discover_egg(EggId::AiCoPilot);

        let ini = cfg.to_ini();
        assert!(ini.contains("primary_name=年糕注入=1\r\n"));
        assert!(ini.contains("partner_name=十四\r\n"));
        assert!(ini.contains("ai_monitor_enabled=0\r\n"));
        assert!(ini.contains("sunbeam_auto_enabled=0\r\n"));
        assert!(!ini.contains("github_token"));

        let reparsed = CatConfig::from_ini(&ini);
        assert_eq!(reparsed.primary_name, "年糕注入=1");
        assert_eq!(reparsed.partner_name, "十四");
        assert!(!reparsed.ai_monitor_enabled);
        assert!(!reparsed.sunbeam_auto_enabled);
        assert_eq!(reparsed.accessory, CatAccessory::Glasses);
        assert_eq!(reparsed.partner_accessory, CatAccessory::Beret);
        assert!(reparsed.is_accessory_unlocked(CatAccessory::Hairclip));
        assert!(reparsed.discovered_eggs.is_discovered(EggId::ButtWigglePounce));
        assert!(reparsed.discovered_eggs.is_discovered(EggId::FocusBuddy));
        assert!(reparsed.discovered_eggs.is_discovered(EggId::AiCoPilot));
        assert_eq!(reparsed.discovered_eggs.count(), 3);
        assert_eq!(reparsed.discovered_eggs.total(), 20);

        // Once names are canonical, to_ini -> from_ini is a lossless fixed point.
        assert_eq!(CatConfig::from_ini(&reparsed.to_ini()), reparsed);
    }
}
