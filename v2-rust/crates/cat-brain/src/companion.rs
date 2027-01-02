//! DeskMew 2.0 温情陪伴子系统（纯 Rust，仅依赖 `glam::Vec2`、标准库与 `cat-brain` 内部基础类型）。
//!
//! 包含三大低打扰、纯正向的桌面陪伴状态机：
//! 1. **番茄钟伴工系统 `FocusTimer`**：25 / 45 分钟专注倒计时，期间提示佩戴眼镜配饰（ID = 8），
//!    重复启动保留最初保存的原配饰，提前终止静默还原无奖励，自然完工还原配饰并奖励 `+5 🐟` 与温情气泡。
//! 2. **午后阳光光斑状态机 `SunbeamController`**：白天（`09:00..=17:30`）偶发或手动开启，
//!    在工作区左下/右下温暖角落铺开斜洒光斑并智能避开猫窝，吸引 1 只完全空闲的小猫慢悠悠踱步走入趴晒，
//!    稳定躺下 `0.6s` 时一次性解锁晒太阳彩蛋；遇拖拽/玩具/番茄钟/隐藏优雅退出，绝不强拉猫。
//! 3. **纯正向心情与桌面小惊喜 `MoodGiftEngine`**：所有互动只做正向累积，自然柔和回归 `0.65` 舒适基线，
//!    永不跌破 `0.55`（无饥饿/惩罚/掉血）；亲密与舒适度攒满并满足启动宽限期与长冷却后，
//!    在猫咪身旁或桌角悄悄放下 `+3 🐟` 小礼盒，鼠标走近或轻点即收获并播放 `1.2s` 柔和撒花淡出。

use glam::Vec2;

use crate::contract::CatMood;
use crate::life::LifeRect;

// =========================================================================
// 公共常量
// =========================================================================

/// 短番茄钟预设（分钟）。
pub const FOCUS_SHORT_MINS: u32 = 25;
/// 长番茄钟预设（分钟）。
pub const FOCUS_LONG_MINS: u32 = 45;
/// 番茄钟自然完成奖励小鱼干数量。
pub const FOCUS_REWARD_FISH: u32 = 5;
/// 专注伴工模式对应的眼镜配饰 ID（与 `CatAccessory::Glasses = 8` 对齐）。
pub const GLASSES_ACCESSORY_ID: u8 = 8;
/// 番茄钟自然完成中文气泡文案。
pub const FOCUS_COMPLETE_BUBBLE_ZH: &str = "专注完成，伸个懒腰喝口水吧 💧";
/// 番茄钟自然完成英文气泡文案。
pub const FOCUS_COMPLETE_BUBBLE_EN: &str = "Focus complete! Stretch & grab some water 💧";

/// 白天阳光自然触发起始时刻（09:00，单位：当日分钟数）。
pub const SUNBEAM_DAY_START_MINS: u32 = 9 * 60;
/// 白天阳光自然触发结束时刻（17:30，单位：当日分钟数，含边界）。
pub const SUNBEAM_DAY_END_MINS: u32 = 17 * 60 + 30;
/// 阳光光斑基准宽度（乘 `scale`）。
pub const SUNBEAM_WIDTH_BASE: f32 = 240.0;
/// 阳光光斑基准高度（乘 `scale`）。
pub const SUNBEAM_HEIGHT_BASE: f32 = 170.0;
/// 阳光自然持续时长下限（秒）。
pub const SUNBEAM_DURATION_MIN_SECS: f32 = 90.0;
/// 阳光自然持续时长上限（秒）。
pub const SUNBEAM_DURATION_MAX_SECS: f32 = 150.0;
/// 阳光自动触发随机冷却下限（秒，15 分钟）。
pub const SUNBEAM_COOLDOWN_MIN_SECS: f32 = 15.0 * 60.0;
/// 阳光自动触发随机冷却上限（秒，28 分钟）。
pub const SUNBEAM_COOLDOWN_MAX_SECS: f32 = 28.0 * 60.0;
/// 稳定躺下触发晒太阳彩蛋的停留时长（秒）。
pub const SUNBEAM_EGG_NAP_SECS: f32 = 0.6;

/// 心情自然回归的舒适基线。
pub const MOOD_COMFORT_BASELINE: f32 = 0.65;
/// 纯正向心情绝对下限（绝不跌破，绝无饥饿/惩罚）。
pub const MOOD_POSITIVE_FLOOR: f32 = 0.55;
/// 触发桌面小礼盒的最低亲密度门槛。
pub const GIFT_AFFECTION_THRESHOLD: f32 = 0.92;
/// 触发桌面小礼盒的最低舒适度门槛。
pub const GIFT_COMFORT_THRESHOLD: f32 = 0.85;
/// 启动宽限期（秒，3 分钟内不急于生成礼盒）。
pub const GIFT_STARTUP_GRACE_SECS: f32 = 180.0;
/// 收获礼盒后的防刷屏长冷却（秒，18 分钟）。
pub const GIFT_COOLDOWN_SECS: f32 = 1080.0;
/// 桌面小礼盒小鱼干奖励数量。
pub const GIFT_REWARD_FISH: u32 = 3;
/// 鼠标走近自动收获礼盒的基准距离（乘 `scale`）。
pub const GIFT_COLLECT_RADIUS_BASE: f32 = 42.0;
/// 鼠标左键点击收获礼盒的基准命中半径（乘 `scale`）。
pub const GIFT_CLICK_RADIUS_BASE: f32 = 52.0;
/// 收获礼盒后柔和撒花淡出时长（秒）。
pub const GIFT_SPARKLE_SECS: f32 = 1.2;
/// 收获礼盒后亲密度回落值（保留温暖余韵同时防止立刻再次爆发）。
pub const GIFT_POST_COLLECT_AFFECTION: f32 = 0.72;

const SUNBEAM_FADE_IN_SECS: f32 = 1.6;
const SUNBEAM_FADE_OUT_SECS: f32 = 1.4;
const SUNBEAM_STROLL_SPEED_BASE: f32 = 72.0;
const SUNBEAM_ARRIVE_RADIUS_BASE: f32 = 14.0;
const SUNBEAM_BED_CLEARANCE_BASE: f32 = 90.0;
const SUNBEAM_CAT_REENTRY_DELAY_SECS: f32 = 3.0;
const SUNBEAM_DUST_RAD_PER_SEC: f32 = 0.75;
const SUNBEAM_DEFAULT_SEED: u64 = 0x504E_BE4A_CA75_2026;

const MOOD_BASELINE_DRIFT_RATE: f32 = 0.0025;
const GIFT_DEFAULT_SEED: u64 = 0x61F7_CA75_B005_2026;

// =========================================================================
// 内部通用工具（纯数值防呆与零依赖 SplitMix64）
// =========================================================================

fn sanitize_dt(dt: f32) -> f32 {
    if dt.is_finite() && dt > 0.0 {
        dt
    } else {
        0.0
    }
}

fn sanitize_scale(scale: f32) -> f32 {
    if scale.is_finite() && scale > 0.0 {
        scale.clamp(0.5, 3.0)
    } else {
        1.0
    }
}

fn sanitize_work_area(rect: LifeRect) -> LifeRect {
    if rect.is_valid()
        && rect.left.is_finite()
        && rect.top.is_finite()
        && rect.right.is_finite()
        && rect.bottom.is_finite()
    {
        rect
    } else {
        LifeRect::default()
    }
}

#[derive(Debug, Clone, Copy)]
struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    fn new(seed: u64, fallback: u64) -> Self {
        Self {
            state: if seed == 0 { fallback } else { seed },
        }
    }

    fn next_unit_f32(&mut self) -> f32 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        ((z >> 40) as f32) / ((1u32 << 24) as f32)
    }

    fn range_f32(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_unit_f32()
    }
}

// =========================================================================
// 1. 🍅 番茄钟伴工系统 FocusTimer
// =========================================================================

/// 番茄钟自然倒计时归零时发出的一次性完工事件。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FocusCompletedEvent {
    /// 需要还原给主猫的原始配饰 ID。
    pub restore_accessory_id: Option<u8>,
    /// 本次专注完工奖励的小鱼干数量（固定 `FOCUS_REWARD_FISH = 5`）。
    pub reward_fish: u32,
    /// 中文温情提醒气泡。
    pub bubble_zh: &'static str,
    /// 英文温情提醒气泡。
    pub bubble_en: &'static str,
}

/// 番茄钟伴工状态机：管理专注倒计时、眼镜配饰覆盖与完工奖励。
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FocusTimer {
    active: bool,
    duration_mins: u32,
    total_secs: f32,
    remaining_secs: f32,
    saved_accessory_id: Option<u8>,
}

impl FocusTimer {
    /// 创建处于空闲状态的番茄钟。
    pub fn new() -> Self {
        Self::default()
    }

    /// 启动或重置一次专注番茄钟。
    ///
    /// - `minutes` 会被保护为至少 `1` 分钟（常规预设为 `FOCUS_SHORT_MINS = 25` 或 `FOCUS_LONG_MINS = 45`）；
    /// - 若番茄钟尚未开启，记录 `current_primary_accessory_id` 以便完工/取消后无损还原；
    /// - 若番茄钟已经在进行中，仅重置倒计时，**严格保留最初记录的 `saved_accessory_id`**，
    ///   避免重复启动时误把临时戴上的眼镜（ID = 8）覆盖成原配饰。
    pub fn start(&mut self, minutes: u32, current_primary_accessory_id: u8) {
        let mins = minutes.max(1);
        if !self.active || self.saved_accessory_id.is_none() {
            self.saved_accessory_id = Some(current_primary_accessory_id);
        }
        let secs = (mins as f32) * 60.0;
        self.active = true;
        self.duration_mins = mins;
        self.total_secs = secs;
        self.remaining_secs = secs;
    }

    /// 提前结束专注番茄钟：返回需要还原的原配饰 ID，不发放小鱼干奖励、不弹完工气泡。
    pub fn stop_early(&mut self) -> Option<u8> {
        if !self.active {
            self.duration_mins = 0;
            self.total_secs = 0.0;
            self.remaining_secs = 0.0;
            return self.saved_accessory_id.take();
        }
        self.active = false;
        self.duration_mins = 0;
        self.total_secs = 0.0;
        self.remaining_secs = 0.0;
        self.saved_accessory_id.take()
    }

    /// 推进番茄钟倒计时；自然归零时自动停表并返回 `Some(FocusCompletedEvent)`。
    pub fn tick(&mut self, dt: f32) -> Option<FocusCompletedEvent> {
        if !self.active {
            return None;
        }
        let dt = sanitize_dt(dt);
        self.remaining_secs = (self.remaining_secs - dt).max(0.0);
        if self.remaining_secs <= 0.0 {
            self.active = false;
            self.duration_mins = 0;
            self.total_secs = 0.0;
            self.remaining_secs = 0.0;
            let restore_accessory_id = self.saved_accessory_id.take();
            return Some(FocusCompletedEvent {
                restore_accessory_id,
                reward_fish: FOCUS_REWARD_FISH,
                bubble_zh: FOCUS_COMPLETE_BUBBLE_ZH,
                bubble_en: FOCUS_COMPLETE_BUBBLE_EN,
            });
        }
        None
    }

    /// 当前番茄钟是否处于专注进行中。
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// 剩余专注秒数（未开启时为 `0.0`）。
    pub fn remaining_secs(&self) -> f32 {
        if self.active {
            self.remaining_secs.max(0.0)
        } else {
            0.0
        }
    }

    /// 向上取整的剩余分钟数（用于托盘/菜单简洁展示；未开启时为 `0`）。
    pub fn remaining_minutes_ceil(&self) -> u32 {
        if !self.active || self.remaining_secs <= 0.0 {
            return 0;
        }
        (self.remaining_secs / 60.0).ceil() as u32
    }

    /// 当前番茄钟设定的总分钟数（未开启时为 `0`）。
    pub fn duration_mins(&self) -> u32 {
        if self.active {
            self.duration_mins
        } else {
            0
        }
    }

    /// 当前专注进度归一化值（`0.0..=1.0`，未开启时为 `0.0`）。
    pub fn progress_01(&self) -> f32 {
        if !self.active || self.total_secs <= 0.0 {
            return 0.0;
        }
        (1.0 - self.remaining_secs / self.total_secs).clamp(0.0, 1.0)
    }

    /// 当前是否请求将主猫配饰临时覆盖为专注眼镜（`GLASSES_ACCESSORY_ID = 8`）。
    pub fn wants_glasses_override(&self) -> bool {
        self.active
    }

    /// 查询当前暂存的原始配饰 ID（用于调试或集成层校验）。
    pub fn saved_accessory_id(&self) -> Option<u8> {
        self.saved_accessory_id
    }
}

// =========================================================================
// 2. ☀️ 午后阳光光斑状态机 SunbeamController
// =========================================================================

/// 午后阳光交互中猫咪所处的阶段。
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum SunbeamPhase {
    /// 当前无小猫参与晒太阳。
    #[default]
    Inactive,
    /// 指定小猫正慢悠悠踱步走向阳光落点。
    StrollingIn { cat_index: usize },
    /// 指定小猫已抵达光斑并进入晒太阳打盹姿态。
    Napping { cat_index: usize, elapsed: f32 },
}

/// `SunbeamPhase` 语义别名，便于集成层按需引用。
pub type SunbeamCatPhase = SunbeamPhase;

/// 给渲染层使用的午后阳光光斑视觉状态。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SunbeamVisualState {
    /// 光斑当前是否可见（包含柔和淡入与淡出阶段）。
    pub active: bool,
    /// 光斑覆盖的逻辑像素矩形（约 `240*s × 170*s`，位于工作区左下或右下角落）。
    pub rect: LifeRect,
    /// 光斑柔和透明淡入淡出系数（`0.0..=1.0`）。
    pub fade_01: f32,
    /// 阳光中悬浮微尘动画相位（弧度，`0..TAU` 循环）。
    pub dust_phase: f32,
    /// 推荐小猫趴晒的舒适中心偏下落点坐标。
    pub nap_pos: Vec2,
}

impl Default for SunbeamVisualState {
    fn default() -> Self {
        Self {
            active: false,
            rect: LifeRect::new(0.0, 0.0, 0.0, 0.0),
            fade_01: 0.0,
            dust_phase: 0.0,
            nap_pos: Vec2::ZERO,
        }
    }
}

/// 传入 `SunbeamController::tick` 的单只猫只读状态快照。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SunbeamCatSnapshot {
    /// 猫咪当前逻辑坐标。
    pub pos: Vec2,
    /// 猫咪是否处于完全地面空闲状态（未在追鼠、未执行原地动作、未入窝/窗沿/躲猫猫）。
    pub is_idle: bool,
    /// 猫咪是否处于忙碌或交互打断状态（点击、摸头、动作播放中等）。
    pub is_busy: bool,
    /// 猫咪是否正在被鼠标拖拽拎起。
    pub is_dragging: bool,
}

impl Default for SunbeamCatSnapshot {
    fn default() -> Self {
        Self {
            pos: Vec2::ZERO,
            is_idle: true,
            is_busy: false,
            is_dragging: false,
        }
    }
}

impl SunbeamCatSnapshot {
    /// 构造一只处于指定位置且完全空闲的小猫快照。
    pub fn idle(pos: Vec2) -> Self {
        Self {
            pos,
            is_idle: true,
            is_busy: false,
            is_dragging: false,
        }
    }

    fn is_eligible(self) -> bool {
        self.pos.is_finite() && self.is_idle && !self.is_busy && !self.is_dragging
    }
}

/// 每帧输入到 `SunbeamController::tick` 的只读环境快照。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SunbeamTickInput {
    /// 当前显示器工作区矩形。
    pub work_area: LifeRect,
    /// 当前渲染缩放比例。
    pub scale: f32,
    /// 本地当前小时（`0..=23`）。
    pub local_hour: u32,
    /// 本地当前分钟（`0..=59`）。
    pub local_minute: u32,
    /// 是否允许白天偶发自动洒下阳光。
    pub auto_enabled: bool,
    /// 猫窝中心坐标（若存在，光斑生成时自动避开猫窝所在一侧角落）。
    pub bed_center: Option<Vec2>,
    /// 是否有活跃玩具（激活时优雅退场不争抢猫）。
    pub toy_active: bool,
    /// 是否正在进行番茄钟伴工（伴工时优雅退场不打扰专注）。
    pub focus_active: bool,
    /// 应用是否处于隐藏或全屏隐身状态。
    pub hidden: bool,
    /// 当前桌面上的猫咪快照（索引 0 为主猫，索引 1 为可选搭子猫）。
    pub cats: [Option<SunbeamCatSnapshot>; 2],
}

impl Default for SunbeamTickInput {
    fn default() -> Self {
        Self {
            work_area: LifeRect::default(),
            scale: 1.0,
            local_hour: 14,
            local_minute: 0,
            auto_enabled: true,
            bed_center: None,
            toy_active: false,
            focus_active: false,
            hidden: false,
            cats: [None, None],
        }
    }
}

/// `SunbeamController::tick` 每帧输出给渲染与运动层的状态指令。
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SunbeamTickOutput {
    /// 光斑视觉参数。
    pub visual: SunbeamVisualState,
    /// 当前参与晒太阳猫咪的状态阶段。
    pub cat_phase: SunbeamPhase,
    /// 猫咪踱步进入光斑期间的目标落点（非踱步期为 `None`）。
    pub stroll_target: Option<Vec2>,
    /// 猫咪踱步期间的真实二维速度矢量（px/s，供运动层直推零滑步）。
    pub stroll_vel: Vec2,
    /// 是否请求当前参与猫咪播放晒太阳打盹动作（由集成层映射至 `CatAction::SunbeamNap`）。
    pub should_nap_action: bool,
    /// 稳定躺下满 `0.6s` 时的一次性彩蛋解锁信号。
    pub unlock_egg: bool,
}

/// 判断给定本地时间是否处于午后/白天阳光自然触发窗口（`09:00..=17:30`）。
pub fn is_daytime_hour(local_hour: u32, local_minute: u32) -> bool {
    SunbeamController::is_daytime_hour(local_hour, local_minute)
}

/// 午后阳光光斑状态机：负责白天偶发、手动开关、避开猫窝选角、空闲猫踱步入光斑与彩蛋触发。
#[derive(Debug, Clone)]
pub struct SunbeamController {
    rng: SplitMix64,
    beam_active: bool,
    is_manual: bool,
    rect: LifeRect,
    nap_pos: Vec2,
    fade_01: f32,
    dust_phase: f32,
    remaining_secs: f32,
    auto_cooldown_secs: f32,
    cat_phase: SunbeamPhase,
    cat_reentry_delay: f32,
    egg_unlocked: bool,
}

impl Default for SunbeamController {
    fn default() -> Self {
        Self::new()
    }
}

impl SunbeamController {
    /// 使用默认随机种子创建午后阳光控制器。
    pub fn new() -> Self {
        Self::with_seed(SUNBEAM_DEFAULT_SEED)
    }

    /// 使用指定随机种子创建可复现的午后阳光控制器（便于测试与回放）。
    pub fn with_seed(seed: u64) -> Self {
        let mut rng = SplitMix64::new(seed, SUNBEAM_DEFAULT_SEED);
        let initial_cd = rng.range_f32(SUNBEAM_COOLDOWN_MIN_SECS, SUNBEAM_COOLDOWN_MAX_SECS);
        Self {
            rng,
            beam_active: false,
            is_manual: false,
            rect: LifeRect::new(0.0, 0.0, 0.0, 0.0),
            nap_pos: Vec2::ZERO,
            fade_01: 0.0,
            dust_phase: 0.0,
            remaining_secs: 0.0,
            auto_cooldown_secs: initial_cd,
            cat_phase: SunbeamPhase::Inactive,
            cat_reentry_delay: 0.0,
            egg_unlocked: false,
        }
    }

    /// 判定给定本地时刻是否属于白天自动洒阳光窗口（`09:00..=17:30`）。
    pub fn is_daytime_hour(local_hour: u32, local_minute: u32) -> bool {
        if local_hour >= 24 || local_minute >= 60 {
            return false;
        }
        let mins = local_hour * 60 + local_minute;
        (SUNBEAM_DAY_START_MINS..=SUNBEAM_DAY_END_MINS).contains(&mins)
    }

    /// 手动开关「☀️ 洒一束阳光」，返回切换后光斑是否处于活跃开启状态。
    pub fn toggle_manual(
        &mut self,
        work_area: LifeRect,
        bed_center: Option<Vec2>,
        scale: f32,
    ) -> bool {
        if self.beam_active {
            self.cancel();
            false
        } else {
            let s = sanitize_scale(scale);
            self.activate_session(work_area, bed_center, s, true);
            true
        }
    }

    /// 优雅退场：关闭光斑目标状态（视觉平滑淡出至 `0.0`）并释放正在参与的小猫。
    pub fn cancel(&mut self) {
        let was_active = self.beam_active;
        self.beam_active = false;
        self.is_manual = false;
        self.remaining_secs = 0.0;
        self.cat_phase = SunbeamPhase::Inactive;
        self.cat_reentry_delay = 0.0;
        if was_active {
            self.auto_cooldown_secs = self.roll_cooldown();
        }
    }

    /// 仅释放正在踱步或打盹的小猫，保留当前光斑继续柔和照耀桌面。
    pub fn cancel_cat_only(&mut self) {
        if !matches!(self.cat_phase, SunbeamPhase::Inactive) {
            self.cat_phase = SunbeamPhase::Inactive;
            self.cat_reentry_delay = SUNBEAM_CAT_REENTRY_DELAY_SECS;
        }
    }

    /// 推进一帧午后阳光状态机，返回光斑视觉、小猫踱步速度、趴晒动作与彩蛋触发信号。
    pub fn tick(&mut self, input: &SunbeamTickInput, dt: f32) -> SunbeamTickOutput {
        let dt = sanitize_dt(dt);
        let s = sanitize_scale(input.scale);

        // 1. 遇到隐藏 / 玩具 / 番茄钟时优雅退场，遵守单一专注原则绝不争抢猫。
        let suppressed = input.hidden || input.toy_active || input.focus_active;
        if suppressed {
            if self.beam_active {
                self.cancel();
            } else {
                self.cat_phase = SunbeamPhase::Inactive;
            }
        }

        // 2. 推进已有光斑的持续时长（自然结束时平滑退场并重置 15..28 分钟冷却）；
        //    若尚未开启且未被抑制，则在白天冷却归零且有空闲猫时自动偶发开启。
        if self.beam_active {
            self.remaining_secs = (self.remaining_secs - dt).max(0.0);
            if self.remaining_secs <= 0.0 {
                self.cancel();
            }
        } else if !suppressed
            && input.auto_enabled
            && Self::is_daytime_hour(input.local_hour, input.local_minute)
        {
            self.auto_cooldown_secs = (self.auto_cooldown_secs - dt).max(0.0);
            let has_idle_cat = input.cats.iter().any(|c| c.is_some_and(|cat| cat.is_eligible()));
            if self.auto_cooldown_secs <= 0.0 && has_idle_cat {
                self.activate_session(input.work_area, input.bed_center, s, false);
            }
        }

        // 4. 推进光斑柔和淡入/淡出与悬浮微尘相位。
        if self.beam_active {
            self.fade_01 = (self.fade_01 + dt / SUNBEAM_FADE_IN_SECS).min(1.0);
        } else {
            self.fade_01 = (self.fade_01 - dt / SUNBEAM_FADE_OUT_SECS).max(0.0);
        }
        if self.beam_active || self.fade_01 > 0.001 {
            self.dust_phase = (self.dust_phase + dt * SUNBEAM_DUST_RAD_PER_SEC) % std::f32::consts::TAU;
        }

        // 5. 推进小猫踱步入光斑 -> 趴晒 -> 0.6s 一次性解锁彩蛋。
        let mut stroll_target = None;
        let mut stroll_vel = Vec2::ZERO;
        let mut should_nap_action = false;
        let mut unlock_egg = false;

        if self.beam_active {
            self.cat_reentry_delay = (self.cat_reentry_delay - dt).max(0.0);
            let arrive_radius = SUNBEAM_ARRIVE_RADIUS_BASE * s;
            let stroll_speed = SUNBEAM_STROLL_SPEED_BASE * s;

            // 若当前尚无小猫参与且冷却已过，挑选 1 只距离光斑最近的完全空闲小猫。
            if matches!(self.cat_phase, SunbeamPhase::Inactive) && self.cat_reentry_delay <= 0.0 {
                if let Some(cat_index) = self.pick_idle_cat(&input.cats) {
                    if let Some(cat) = input.cats[cat_index] {
                        if cat.pos.distance(self.nap_pos) <= arrive_radius {
                            self.cat_phase = SunbeamPhase::Napping {
                                cat_index,
                                elapsed: 0.0,
                            };
                        } else {
                            self.cat_phase = SunbeamPhase::StrollingIn { cat_index };
                        }
                    }
                }
            }

            match self.cat_phase {
                SunbeamPhase::Inactive => {}
                SunbeamPhase::StrollingIn { cat_index } => {
                    match input.cats.get(cat_index).copied().flatten() {
                        Some(cat) if cat.is_eligible() => {
                            let delta = self.nap_pos - cat.pos;
                            let dist = delta.length();
                            if dist <= arrive_radius {
                                self.cat_phase = SunbeamPhase::Napping {
                                    cat_index,
                                    elapsed: 0.0,
                                };
                                should_nap_action = true;
                            } else {
                                let dir = delta / dist;
                                let speed = if dt > 0.0 {
                                    stroll_speed.min(dist / dt)
                                } else {
                                    stroll_speed
                                };
                                stroll_target = Some(self.nap_pos);
                                stroll_vel = dir * speed;
                            }
                        }
                        _ => {
                            self.cat_phase = SunbeamPhase::Inactive;
                            self.cat_reentry_delay = SUNBEAM_CAT_REENTRY_DELAY_SECS;
                        }
                    }
                }
                SunbeamPhase::Napping { cat_index, elapsed } => {
                    match input.cats.get(cat_index).copied().flatten() {
                        Some(cat) if cat.is_eligible() => {
                            let new_elapsed = elapsed + dt;
                            self.cat_phase = SunbeamPhase::Napping {
                                cat_index,
                                elapsed: new_elapsed,
                            };
                            should_nap_action = true;
                            if !self.egg_unlocked && new_elapsed >= SUNBEAM_EGG_NAP_SECS {
                                self.egg_unlocked = true;
                                unlock_egg = true;
                            }
                        }
                        _ => {
                            self.cat_phase = SunbeamPhase::Inactive;
                            self.cat_reentry_delay = SUNBEAM_CAT_REENTRY_DELAY_SECS;
                        }
                    }
                }
            }
        } else {
            self.cat_phase = SunbeamPhase::Inactive;
        }

        SunbeamTickOutput {
            visual: self.visual_state(),
            cat_phase: self.cat_phase,
            stroll_target,
            stroll_vel,
            should_nap_action,
            unlock_egg,
        }
    }

    /// 光斑逻辑上是否处于开启状态（不含关闭后的淡出尾声）。
    pub fn is_active(&self) -> bool {
        self.beam_active
    }

    /// 当前阳光会话是否由用户手动开启。
    pub fn is_manual(&self) -> bool {
        self.beam_active && self.is_manual
    }

    /// 查询当前参与小猫的阶段状态。
    pub fn cat_phase(&self) -> SunbeamPhase {
        self.cat_phase
    }

    /// 查询当前光斑视觉快照（含淡出尾声期间的 `fade_01`）。
    pub fn visual_state(&self) -> SunbeamVisualState {
        SunbeamVisualState {
            active: self.beam_active || self.fade_01 > 0.001,
            rect: self.rect,
            fade_01: self.fade_01,
            dust_phase: self.dust_phase,
            nap_pos: self.nap_pos,
        }
    }

    /// 当前阳光会话剩余持续秒数（未开启时为 `0.0`）。
    pub fn remaining_secs(&self) -> f32 {
        if self.beam_active {
            self.remaining_secs.max(0.0)
        } else {
            0.0
        }
    }

    /// 距离下一次允许白天自动触发阳光的剩余冷却秒数。
    pub fn cooldown_remaining_secs(&self) -> f32 {
        self.auto_cooldown_secs.max(0.0)
    }

    /// 是否已经触发过晒太阳彩蛋。
    pub fn has_unlocked_egg(&self) -> bool {
        self.egg_unlocked
    }

    fn activate_session(
        &mut self,
        work_area: LifeRect,
        bed_center: Option<Vec2>,
        scale: f32,
        manual: bool,
    ) {
        let (rect, nap_pos) = self.compute_sunbeam_layout(work_area, bed_center, scale);
        self.beam_active = true;
        self.is_manual = manual;
        self.rect = rect;
        self.nap_pos = nap_pos;
        self.remaining_secs = self
            .rng
            .range_f32(SUNBEAM_DURATION_MIN_SECS, SUNBEAM_DURATION_MAX_SECS);
        self.cat_phase = SunbeamPhase::Inactive;
        self.cat_reentry_delay = 0.0;
    }

    fn roll_cooldown(&mut self) -> f32 {
        self.rng
            .range_f32(SUNBEAM_COOLDOWN_MIN_SECS, SUNBEAM_COOLDOWN_MAX_SECS)
    }

    fn pick_idle_cat(&self, cats: &[Option<SunbeamCatSnapshot>; 2]) -> Option<usize> {
        let mut best: Option<(usize, f32)> = None;
        for (idx, maybe_cat) in cats.iter().enumerate() {
            if let Some(cat) = maybe_cat {
                if cat.is_eligible() {
                    let dist = cat.pos.distance(self.nap_pos);
                    if best.map_or(true, |(_, best_dist)| dist < best_dist) {
                        best = Some((idx, dist));
                    }
                }
            }
        }
        best.map(|(idx, _)| idx)
    }

    fn compute_sunbeam_layout(
        &mut self,
        work_area: LifeRect,
        bed_center: Option<Vec2>,
        scale: f32,
    ) -> (LifeRect, Vec2) {
        let area = sanitize_work_area(work_area);
        let area_w = area.width();
        let area_h = area.height();

        let patch_w = (SUNBEAM_WIDTH_BASE * scale)
            .min(area_w * 0.65)
            .max(80.0_f32.min(area_w));
        let patch_h = (SUNBEAM_HEIGHT_BASE * scale)
            .min(area_h * 0.55)
            .max(60.0_f32.min(area_h));

        let margin_x = (36.0 * scale).min((area_w - patch_w).max(0.0) * 0.5);
        let margin_y = (10.0 * scale).min((area_h - patch_h).max(0.0) * 0.5);

        let left_rect = LifeRect::new(
            area.left + margin_x,
            area.bottom - margin_y - patch_h,
            area.left + margin_x + patch_w,
            area.bottom - margin_y,
        );
        let right_rect = LifeRect::new(
            area.right - margin_x - patch_w,
            area.bottom - margin_y - patch_h,
            area.right - margin_x,
            area.bottom - margin_y,
        );

        let clearance = SUNBEAM_BED_CLEARANCE_BASE * scale;
        let chosen = match bed_center.filter(|b| b.is_finite()) {
            Some(bed) => {
                let left_hit = rect_contains_with_margin(left_rect, bed, clearance);
                let right_hit = rect_contains_with_margin(right_rect, bed, clearance);
                if left_hit && !right_hit {
                    right_rect
                } else if right_hit && !left_hit {
                    left_rect
                } else if left_hit && right_hit {
                    let left_dist = rect_center(left_rect).distance(bed);
                    let right_dist = rect_center(right_rect).distance(bed);
                    if right_dist >= left_dist {
                        right_rect
                    } else {
                        left_rect
                    }
                } else if self.rng.next_unit_f32() < 0.5 {
                    left_rect
                } else {
                    right_rect
                }
            }
            None => {
                if self.rng.next_unit_f32() < 0.5 {
                    left_rect
                } else {
                    right_rect
                }
            }
        };

        let safe_mx = (42.0 * scale).min(area_w * 0.25);
        let safe_my = (32.0 * scale).min(area_h * 0.25);
        let raw_nap = Vec2::new(
            0.5 * (chosen.left + chosen.right),
            chosen.top + chosen.height() * 0.72,
        );
        let nap_pos = Vec2::new(
            raw_nap.x.clamp(area.left + safe_mx, area.right - safe_mx),
            raw_nap.y.clamp(area.top + safe_my, area.bottom - safe_my),
        );

        (chosen, nap_pos)
    }
}

fn rect_center(r: LifeRect) -> Vec2 {
    Vec2::new(0.5 * (r.left + r.right), 0.5 * (r.top + r.bottom))
}

fn rect_contains_with_margin(r: LifeRect, p: Vec2, margin: f32) -> bool {
    p.x >= r.left - margin
        && p.x <= r.right + margin
        && p.y >= r.top - margin
        && p.y <= r.bottom + margin
}

// =========================================================================
// 3. 🎁 纯正向猫咪心情 & 桌面小惊喜 MoodGiftEngine
// =========================================================================

/// 推动猫咪正向心情增长的互动事件类别。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MoodBoostKind {
    /// 连续轻抚猫头（按帧 `dt` 传入）。
    PetTick,
    /// 连续挠下巴（按帧 `dt` 传入）。
    ChinScratchTick,
    /// 喂食猫条舔舐（按次权重 `1.0` 传入）。
    TreatLick,
    /// 完成一次番茄钟专注陪伴（按次权重 `1.0` 传入）。
    FocusComplete,
    /// 听音乐摇头律动（按帧 `dt` 传入）。
    MusicVibeTick,
    /// 午后光斑趴晒打盹（按帧 `dt` 传入）。
    SunbeamNapTick,
    /// 打字伴工轻敲鼓励（按次权重 `1.0` 传入）。
    TypingBonus,
}

/// 桌面悄悄放下的小惊喜礼盒状态。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeskGiftState {
    /// 礼盒当前是否在桌面上显示（含收获后的 `1.2s` 撒花淡出阶段）。
    pub active: bool,
    /// 礼盒逻辑坐标。
    pub pos: Vec2,
    /// 礼盒自生成以来的存活秒数。
    pub age_secs: f32,
    /// 是否已被用户收获进入撒花淡出阶段。
    pub collected: bool,
    /// 收获后的柔和撒花淡出剩余秒数（由 `1.2s` 递减至 `0.0` 后隐藏）。
    pub sparkle_secs: f32,
    /// 礼盒内含小鱼干数量（默认 `3`）。
    pub reward_fish: u32,
}

impl Default for DeskGiftState {
    fn default() -> Self {
        Self {
            active: false,
            pos: Vec2::ZERO,
            age_secs: 0.0,
            collected: false,
            sparkle_secs: 0.0,
            reward_fish: 0,
        }
    }
}

/// 每帧输入到 `MoodGiftEngine::tick` 的只读环境快照。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GiftTickInput {
    /// 当前显示器工作区矩形。
    pub work_area: LifeRect,
    /// 主猫当前坐标（优先在其附近安全区域放下礼盒）。
    pub cat_pos: Vec2,
    /// 主猫当前是否处于空闲状态（仅空闲时悄悄放礼盒，不打断追鼠/动作）。
    pub cat_idle: bool,
    /// 当前渲染缩放比例。
    pub scale: f32,
    /// 当前鼠标逻辑坐标（用于判断走近自动收获与避免生成在光标正下方）。
    pub cursor_pos: Vec2,
    /// 本帧是否发生鼠标左键点击。
    pub left_clicked: bool,
    /// 是否抑制新礼盒生成（如全屏隐身、隐藏模式）。
    pub suppressed: bool,
}

impl Default for GiftTickInput {
    fn default() -> Self {
        Self {
            work_area: LifeRect::default(),
            cat_pos: Vec2::new(960.0, 960.0),
            cat_idle: true,
            scale: 1.0,
            cursor_pos: Vec2::new(200.0, 200.0),
            left_clicked: false,
            suppressed: false,
        }
    }
}

/// `MoodGiftEngine::tick` 每帧输出。
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct GiftTickOutput {
    /// 当前桌面礼盒状态快照。
    pub gift: DeskGiftState,
    /// 本帧是否刚刚新放下一个桌面小礼盒。
    pub just_spawned: bool,
    /// 本帧是否刚刚收获礼盒并返回小鱼干数量。
    pub just_collected: Option<u32>,
}

/// 纯正向猫咪心情与桌面小惊喜状态引擎。
#[derive(Debug, Clone)]
pub struct MoodGiftEngine {
    rng: SplitMix64,
    mood: CatMood,
    gift: DeskGiftState,
    uptime_secs: f32,
    spawn_cooldown_secs: f32,
}

impl Default for MoodGiftEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl MoodGiftEngine {
    /// 使用默认心情与随机种子创建纯正向心情与礼盒引擎。
    pub fn new() -> Self {
        Self::with_seed(GIFT_DEFAULT_SEED)
    }

    /// 使用指定随机种子创建可复现的引擎（便于测试与回放）。
    pub fn with_seed(seed: u64) -> Self {
        Self::with_initial_state(seed, CatMood::default(), 0.0, 0.0)
    }

    /// 使用显式初始心情、已运行时间与冷却构造引擎（便于存档恢复与单元测试）。
    ///
    /// 所有心情分量都会被安全钳位到 `[MOOD_POSITIVE_FLOOR, 1.0]`，严格守住纯正向红线。
    pub fn with_initial_state(
        seed: u64,
        mood: CatMood,
        uptime_secs: f32,
        spawn_cooldown_secs: f32,
    ) -> Self {
        Self {
            rng: SplitMix64::new(seed, GIFT_DEFAULT_SEED),
            mood: clamp_positive_mood(mood),
            gift: DeskGiftState::default(),
            uptime_secs: sanitize_dt(uptime_secs),
            spawn_cooldown_secs: sanitize_dt(spawn_cooldown_secs),
        }
    }

    /// 根据正向互动自然推高猫咪亲密度与舒适度（上限 `1.0`，绝不产生负面扣减）。
    pub fn apply_boost(&mut self, kind: MoodBoostKind, dt_or_weight: f32) {
        let w = sanitize_dt(dt_or_weight);
        if w <= 0.0 {
            return;
        }
        let (d_affection, d_comfort, d_energy) = match kind {
            MoodBoostKind::PetTick => (0.045 * w, 0.040 * w, 0.0),
            MoodBoostKind::ChinScratchTick => (0.055 * w, 0.050 * w, 0.0),
            MoodBoostKind::TreatLick => (0.080 * w, 0.070 * w, 0.040 * w),
            MoodBoostKind::FocusComplete => (0.160 * w, 0.120 * w, 0.020 * w),
            MoodBoostKind::MusicVibeTick => (0.014 * w, 0.022 * w, 0.006 * w),
            MoodBoostKind::SunbeamNapTick => (0.016 * w, 0.032 * w, 0.025 * w),
            MoodBoostKind::TypingBonus => (0.012 * w, 0.010 * w, 0.0),
        };
        self.mood.affection = (self.mood.affection + d_affection).clamp(MOOD_POSITIVE_FLOOR, 1.0);
        self.mood.comfort = (self.mood.comfort + d_comfort).clamp(MOOD_POSITIVE_FLOOR, 1.0);
        self.mood.energy = (self.mood.energy + d_energy).clamp(MOOD_POSITIVE_FLOOR, 1.0);
    }

    /// 检测鼠标走近（`< 42.0 * scale`）或左键点击礼盒，命中即收获 `+3 🐟` 并进入 `1.2s` 撒花淡出。
    pub fn try_collect_at(
        &mut self,
        cursor_pos: Vec2,
        left_clicked: bool,
        scale: f32,
    ) -> Option<u32> {
        if !self.gift.active || self.gift.collected || !cursor_pos.is_finite() {
            return None;
        }
        let s = sanitize_scale(scale);
        let dist = cursor_pos.distance(self.gift.pos);
        let near_hover = dist < GIFT_COLLECT_RADIUS_BASE * s;
        let clicked_hit = left_clicked && dist < GIFT_CLICK_RADIUS_BASE * s;
        if !near_hover && !clicked_hit {
            return None;
        }

        let reward = self.gift.reward_fish;
        self.gift.collected = true;
        self.gift.sparkle_secs = GIFT_SPARKLE_SECS;
        self.mood.affection = self
            .mood
            .affection
            .min(GIFT_POST_COLLECT_AFFECTION)
            .max(MOOD_POSITIVE_FLOOR);
        self.spawn_cooldown_secs = GIFT_COOLDOWN_SECS;
        Some(reward)
    }

    /// 推进一帧纯正向心情平滑回归、桌面小礼盒生成、自动收获检测与撒花淡出。
    pub fn tick(&mut self, input: &GiftTickInput, dt: f32) -> GiftTickOutput {
        let dt = sanitize_dt(dt);
        let s = sanitize_scale(input.scale);

        self.uptime_secs += dt;
        self.spawn_cooldown_secs = (self.spawn_cooldown_secs - dt).max(0.0);

        // 1. 心情自然柔和回归舒适基线 0.65，绝不跌破 0.55。
        let alpha = 1.0 - (-MOOD_BASELINE_DRIFT_RATE * dt).exp();
        self.mood.affection = drift_toward_baseline(self.mood.affection, alpha);
        self.mood.comfort = drift_toward_baseline(self.mood.comfort, alpha);
        self.mood.energy = drift_toward_baseline(self.mood.energy, alpha);

        let mut just_spawned = false;
        let mut just_collected = None;

        // 2. 更新已有礼盒（未收获检测光标靠近/点击；已收获递减撒花时长至 0 彻底隐藏）。
        if self.gift.active {
            self.gift.age_secs += dt;
            if self.gift.collected {
                self.gift.sparkle_secs = (self.gift.sparkle_secs - dt).max(0.0);
                if self.gift.sparkle_secs <= 0.0 {
                    self.gift = DeskGiftState::default();
                }
            } else {
                just_collected = self.try_collect_at(input.cursor_pos, input.left_clicked, s);
            }
        }

        // 3. 满足高亲密 + 高舒适 + 180s 启动宽限 + 18min 长冷却 + 猫空闲 + 无礼盒 -> 悄悄放礼盒。
        if !self.gift.active
            && !input.suppressed
            && input.cat_idle
            && self.uptime_secs >= GIFT_STARTUP_GRACE_SECS
            && self.spawn_cooldown_secs <= 0.0
            && self.mood.affection >= GIFT_AFFECTION_THRESHOLD
            && self.mood.comfort >= GIFT_COMFORT_THRESHOLD
        {
            let pos = self.compute_gift_pos(input.work_area, input.cat_pos, input.cursor_pos, s);
            self.gift = DeskGiftState {
                active: true,
                pos,
                age_secs: 0.0,
                collected: false,
                sparkle_secs: 0.0,
                reward_fish: GIFT_REWARD_FISH,
            };
            just_spawned = true;
        }

        GiftTickOutput {
            gift: self.gift,
            just_spawned,
            just_collected,
        }
    }

    /// 主动清理当前桌面礼盒（例如用户切出或重置桌面状态时调用）。
    pub fn clear_gift(&mut self) {
        self.gift = DeskGiftState::default();
    }

    /// 获取当前猫咪心情快照。
    pub fn mood(&self) -> CatMood {
        self.mood
    }

    /// 获取当前桌面礼盒状态快照。
    pub fn gift_state(&self) -> DeskGiftState {
        self.gift
    }

    /// 获取累计运行秒数（用于排查启动宽限期）。
    pub fn uptime_secs(&self) -> f32 {
        self.uptime_secs
    }

    /// 获取距离下次允许生成礼盒的剩余长冷却秒数。
    pub fn spawn_cooldown_remaining(&self) -> f32 {
        self.spawn_cooldown_secs
    }

    fn compute_gift_pos(
        &mut self,
        work_area: LifeRect,
        cat_pos: Vec2,
        cursor_pos: Vec2,
        scale: f32,
    ) -> Vec2 {
        let area = sanitize_work_area(work_area);
        let mx = (48.0 * scale).min(area.width() * 0.25);
        let my = (44.0 * scale).min(area.height() * 0.25);
        let clamp_pos = |p: Vec2| {
            Vec2::new(
                p.x.clamp(area.left + mx, area.right - mx),
                p.y.clamp(area.top + my, area.bottom - my),
            )
        };

        let side_sign = if self.rng.next_unit_f32() < 0.5 {
            1.0
        } else {
            -1.0
        };
        let base_cat = if cat_pos.is_finite() {
            cat_pos
        } else {
            Vec2::new(0.5 * (area.left + area.right), area.bottom - my)
        };

        let candidates = [
            clamp_pos(base_cat + Vec2::new(side_sign * 76.0 * scale, 10.0 * scale)),
            clamp_pos(base_cat + Vec2::new(-side_sign * 76.0 * scale, 10.0 * scale)),
            clamp_pos(Vec2::new(area.right - mx - 24.0 * scale, area.bottom - my)),
            clamp_pos(Vec2::new(area.left + mx + 24.0 * scale, area.bottom - my)),
        ];

        if !cursor_pos.is_finite() {
            return candidates[0];
        }

        let min_cursor_dist = (GIFT_COLLECT_RADIUS_BASE + 36.0) * scale;
        for cand in candidates {
            if cand.distance(cursor_pos) >= min_cursor_dist {
                return cand;
            }
        }

        let mut farthest = candidates[0];
        let mut best_dist = farthest.distance(cursor_pos);
        for cand in candidates.iter().copied().skip(1) {
            let d = cand.distance(cursor_pos);
            if d > best_dist {
                best_dist = d;
                farthest = cand;
            }
        }
        farthest
    }
}

fn clamp_positive_mood(mood: CatMood) -> CatMood {
    let clamp_one = |v: f32| {
        if v.is_finite() {
            v.clamp(MOOD_POSITIVE_FLOOR, 1.0)
        } else {
            MOOD_COMFORT_BASELINE
        }
    };
    CatMood {
        energy: clamp_one(mood.energy),
        affection: clamp_one(mood.affection),
        comfort: clamp_one(mood.comfort),
    }
}

fn drift_toward_baseline(value: f32, alpha: f32) -> f32 {
    let next = value + (MOOD_COMFORT_BASELINE - value) * alpha;
    next.clamp(MOOD_POSITIVE_FLOOR, 1.0)
}

// =========================================================================
// 单元测试
// =========================================================================

#[cfg(test)]
mod tests {
    use super::*;

    // ---- FocusTimer 测试 ----

    #[test]
    fn focus_timer_completes_25_and_45_min_sessions_with_reward_and_bubble() {
        let mut timer = FocusTimer::new();
        assert!(!timer.is_active());
        assert!(!timer.wants_glasses_override());
        assert_eq!(timer.remaining_secs(), 0.0);
        assert_eq!(timer.remaining_minutes_ceil(), 0);
        assert_eq!(timer.duration_mins(), 0);
        assert_eq!(timer.progress_01(), 0.0);

        // 25 分钟自然完工
        timer.start(FOCUS_SHORT_MINS, 3);
        assert!(timer.is_active());
        assert!(timer.wants_glasses_override());
        assert_eq!(timer.duration_mins(), 25);
        assert_eq!(timer.remaining_minutes_ceil(), 25);
        assert_eq!(timer.saved_accessory_id(), Some(3));
        assert!((timer.progress_01() - 0.0).abs() < 1e-5);

        assert!(timer.tick(750.0).is_none());
        assert!((timer.progress_01() - 0.5).abs() < 1e-4);
        assert_eq!(timer.remaining_minutes_ceil(), 13);

        let evt = timer
            .tick(750.0)
            .expect("25-min focus timer should complete at 1500s");
        assert_eq!(evt.restore_accessory_id, Some(3));
        assert_eq!(evt.reward_fish, FOCUS_REWARD_FISH);
        assert_eq!(evt.bubble_zh, "专注完成，伸个懒腰喝口水吧 💧");
        assert_eq!(evt.bubble_en, "Focus complete! Stretch & grab some water 💧");
        assert!(!timer.is_active());
        assert!(!timer.wants_glasses_override());
        assert_eq!(timer.saved_accessory_id(), None);

        // 45 分钟自然完工
        timer.start(FOCUS_LONG_MINS, 0);
        assert_eq!(timer.duration_mins(), 45);
        assert_eq!(timer.remaining_minutes_ceil(), 45);
        assert!(timer.tick(2699.5).is_none());
        assert_eq!(timer.remaining_minutes_ceil(), 1);
        let evt_long = timer
            .tick(0.5)
            .expect("45-min focus timer should complete at 2700s");
        assert_eq!(evt_long.restore_accessory_id, Some(0));
        assert_eq!(evt_long.reward_fish, 5);
        assert!(!timer.is_active());
    }

    #[test]
    fn focus_timer_stop_early_restores_accessory_without_reward_and_restart_preserves_original() {
        let mut timer = FocusTimer::new();
        timer.start(FOCUS_SHORT_MINS, 4);
        assert!(timer.tick(300.0).is_none());

        // 运行中重复启动（此时主猫戴着眼镜 ID = 8）：重置计时但保留最初保存的配饰 ID = 4。
        timer.start(FOCUS_LONG_MINS, GLASSES_ACCESSORY_ID);
        assert_eq!(timer.duration_mins(), 45);
        assert!((timer.remaining_secs() - 2700.0).abs() < 1e-4);
        assert_eq!(timer.saved_accessory_id(), Some(4));

        // 提前取消：还原最初原配饰 4，且无奖励/后续 tick 不触发完工事件。
        let restored = timer.stop_early();
        assert_eq!(restored, Some(4));
        assert!(!timer.is_active());
        assert!(!timer.wants_glasses_override());
        assert_eq!(timer.saved_accessory_id(), None);
        assert!(timer.tick(10.0).is_none());
        assert_eq!(timer.stop_early(), None);
    }

    // ---- SunbeamController 测试 ----

    #[test]
    fn sunbeam_daytime_hour_boundaries() {
        assert!(!SunbeamController::is_daytime_hour(8, 59));
        assert!(SunbeamController::is_daytime_hour(9, 0));
        assert!(SunbeamController::is_daytime_hour(14, 15));
        assert!(SunbeamController::is_daytime_hour(17, 30));
        assert!(!SunbeamController::is_daytime_hour(17, 31));
        assert!(!SunbeamController::is_daytime_hour(23, 0));
        assert!(!SunbeamController::is_daytime_hour(24, 0));
        assert!(!SunbeamController::is_daytime_hour(12, 60));
    }

    #[test]
    fn sunbeam_manual_toggle_avoids_cat_bed_corner() {
        let area = LifeRect::new(0.0, 0.0, 1920.0, 1040.0);
        let mid_x = 960.0;

        // 猫窝在右下角 -> 光斑必选左下角。
        for seed in 1..=12 {
            let mut ctrl = SunbeamController::with_seed(seed);
            let on = ctrl.toggle_manual(area, Some(Vec2::new(1760.0, 990.0)), 1.0);
            assert!(on);
            assert!(ctrl.is_active());
            assert!(
                ctrl.visual_state().nap_pos.x < mid_x,
                "sunbeam must pick bottom-left when bed is bottom-right"
            );

            // 再次手动切换关闭。
            let off = ctrl.toggle_manual(area, Some(Vec2::new(1760.0, 990.0)), 1.0);
            assert!(!off);
            assert!(!ctrl.is_active());
        }

        // 猫窝在左下角 -> 光斑必选右下角。
        for seed in 1..=12 {
            let mut ctrl = SunbeamController::with_seed(seed);
            let on = ctrl.toggle_manual(area, Some(Vec2::new(160.0, 990.0)), 1.0);
            assert!(on);
            assert!(
                ctrl.visual_state().nap_pos.x > mid_x,
                "sunbeam must pick bottom-right when bed is bottom-left"
            );
        }
    }

    #[test]
    fn sunbeam_idle_cat_strolls_in_naps_and_unlocks_egg_once() {
        let area = LifeRect::new(0.0, 0.0, 1920.0, 1040.0);
        let mut ctrl = SunbeamController::with_seed(42);
        assert!(ctrl.toggle_manual(area, Some(Vec2::new(1760.0, 990.0)), 1.0));
        let target = ctrl.visual_state().nap_pos;

        let mut cat_pos = target + Vec2::new(180.0, -40.0);
        let mut saw_stroll = false;
        let mut entered_nap = false;
        let mut egg_unlock_count = 0u32;

        for _ in 0..400 {
            let input = SunbeamTickInput {
                work_area: area,
                scale: 1.0,
                local_hour: 14,
                local_minute: 30,
                auto_enabled: true,
                bed_center: Some(Vec2::new(1760.0, 990.0)),
                toy_active: false,
                focus_active: false,
                hidden: false,
                cats: [Some(SunbeamCatSnapshot::idle(cat_pos)), None],
            };
            let out = ctrl.tick(&input, 0.05);
            if matches!(out.cat_phase, SunbeamPhase::StrollingIn { cat_index: 0 }) {
                saw_stroll = true;
                assert_eq!(out.stroll_target, Some(target));
                assert!(out.stroll_vel.length() > 0.1);
                assert!(!out.should_nap_action);
                cat_pos += out.stroll_vel * 0.05;
            } else if matches!(out.cat_phase, SunbeamPhase::Napping { cat_index: 0, .. }) {
                entered_nap = true;
                assert_eq!(out.stroll_vel, Vec2::ZERO);
                assert!(out.should_nap_action);
                if out.unlock_egg {
                    egg_unlock_count += 1;
                }
            }
        }

        assert!(saw_stroll, "idle cat should stroll toward sunbeam");
        assert!(entered_nap, "cat should transition into Napping on arrival");
        assert_eq!(
            egg_unlock_count, 1,
            "sunbeam egg should unlock exactly once after 0.6s of napping"
        );
        assert!(ctrl.has_unlocked_egg());

        // 拖拽打断：优雅释放小猫，不强拉猫。
        let dragged_input = SunbeamTickInput {
            work_area: area,
            scale: 1.0,
            local_hour: 14,
            local_minute: 30,
            auto_enabled: true,
            bed_center: Some(Vec2::new(1760.0, 990.0)),
            toy_active: false,
            focus_active: false,
            hidden: false,
            cats: [
                Some(SunbeamCatSnapshot {
                    pos: cat_pos,
                    is_idle: true,
                    is_busy: false,
                    is_dragging: true,
                }),
                None,
            ],
        };
        let out_drag = ctrl.tick(&dragged_input, 0.05);
        assert_eq!(out_drag.cat_phase, SunbeamPhase::Inactive);
        assert!(!out_drag.should_nap_action);
        assert_eq!(out_drag.stroll_vel, Vec2::ZERO);
    }

    #[test]
    fn sunbeam_auto_triggers_only_in_daytime_after_cooldown() {
        let area = LifeRect::new(0.0, 0.0, 1920.0, 1040.0);
        let mut ctrl = SunbeamController::with_seed(99);
        let initial_cd = ctrl.cooldown_remaining_secs();
        assert!((SUNBEAM_COOLDOWN_MIN_SECS..=SUNBEAM_COOLDOWN_MAX_SECS).contains(&initial_cd));

        // 夜间（21:00）即使经过很长时间也不会自动触发。
        let night_input = SunbeamTickInput {
            work_area: area,
            local_hour: 21,
            local_minute: 0,
            auto_enabled: true,
            cats: [Some(SunbeamCatSnapshot::idle(Vec2::new(500.0, 900.0))), None],
            ..SunbeamTickInput::default()
        };
        let out_night = ctrl.tick(&night_input, initial_cd + 300.0);
        assert!(!ctrl.is_active());
        assert!(!out_night.visual.active);

        // 白天（14:00）冷却归零且存在空闲猫时自动开启。
        let day_input = SunbeamTickInput {
            local_hour: 14,
            local_minute: 0,
            ..night_input
        };
        let out_day = ctrl.tick(&day_input, initial_cd + 1.0);
        assert!(ctrl.is_active());
        assert!(out_day.visual.active);
        assert!((SUNBEAM_DURATION_MIN_SECS..=SUNBEAM_DURATION_MAX_SECS).contains(&ctrl.remaining_secs()));
    }

    // ---- MoodGiftEngine 测试 ----

    #[test]
    fn mood_never_drops_below_positive_floor_and_drifts_to_baseline() {
        let mut engine = MoodGiftEngine::with_initial_state(
            7,
            CatMood {
                energy: 0.1,
                affection: 0.0,
                comfort: -0.5,
            },
            0.0,
            0.0,
        );
        // 构造即守住 >= 0.55 下限。
        let m0 = engine.mood();
        assert!(m0.energy >= MOOD_POSITIVE_FLOOR);
        assert!(m0.affection >= MOOD_POSITIVE_FLOOR);
        assert!(m0.comfort >= MOOD_POSITIVE_FLOOR);

        // 长时间无互动后柔和回升/回归至舒适基线 0.65，绝不掉血。
        let input = GiftTickInput {
            suppressed: true,
            ..GiftTickInput::default()
        };
        for _ in 0..200 {
            engine.tick(&input, 30.0);
        }
        let m_after = engine.mood();
        assert!((m_after.affection - MOOD_COMFORT_BASELINE).abs() < 0.01);
        assert!((m_after.comfort - MOOD_COMFORT_BASELINE).abs() < 0.01);
        assert!((m_after.energy - MOOD_COMFORT_BASELINE).abs() < 0.01);

        // 即使推满 1.0 再放置数小时，也只柔和回到 0.65，绝不低于 0.55。
        engine.apply_boost(MoodBoostKind::FocusComplete, 2.0);
        engine.apply_boost(MoodBoostKind::ChinScratchTick, 10.0);
        assert!((engine.mood().affection - 1.0).abs() < 1e-4);
        for _ in 0..400 {
            engine.tick(&input, 30.0);
            let m = engine.mood();
            assert!(m.affection >= MOOD_POSITIVE_FLOOR);
            assert!(m.comfort >= MOOD_POSITIVE_FLOOR);
            assert!(m.energy >= MOOD_POSITIVE_FLOOR);
        }
        assert!((engine.mood().affection - MOOD_COMFORT_BASELINE).abs() < 0.01);
    }

    #[test]
    fn mood_gift_spawns_collects_sparkles_and_enforces_cooldown() {
        let mut engine = MoodGiftEngine::with_seed(123);
        let base_input = GiftTickInput {
            work_area: LifeRect::new(0.0, 0.0, 1920.0, 1040.0),
            cat_pos: Vec2::new(900.0, 950.0),
            cat_idle: true,
            scale: 1.0,
            cursor_pos: Vec2::new(200.0, 200.0),
            left_clicked: false,
            suppressed: false,
        };

        // 先推高心情，但在 180s 启动宽限期内不会立刻放礼盒。
        engine.apply_boost(MoodBoostKind::FocusComplete, 2.0);
        engine.apply_boost(MoodBoostKind::PetTick, 5.0);
        assert!(engine.mood().affection >= GIFT_AFFECTION_THRESHOLD);
        assert!(engine.mood().comfort >= GIFT_COMFORT_THRESHOLD);

        let early_out = engine.tick(&base_input, 60.0);
        assert!(!early_out.just_spawned);
        assert!(!early_out.gift.active);

        // 越过 180s 启动宽限期后再补足正向心情，猫咪空闲时悄悄放下 +3 🐟 礼盒。
        engine.tick(&base_input, 125.0);
        engine.apply_boost(MoodBoostKind::FocusComplete, 2.0);
        let spawn_out = engine.tick(&base_input, 0.1);
        assert!(spawn_out.just_spawned);
        assert!(spawn_out.gift.active);
        assert!(!spawn_out.gift.collected);
        assert_eq!(spawn_out.gift.reward_fish, GIFT_REWARD_FISH);
        assert!(base_input.work_area.contains(spawn_out.gift.pos));

        let gift_pos = spawn_out.gift.pos;

        // 鼠标较远时不误触收获。
        assert_eq!(
            engine.try_collect_at(gift_pos + Vec2::new(80.0, 0.0), false, 1.0),
            None
        );

        // 鼠标走近（< 42 * scale）即收获 +3 🐟，进入 1.2s 撒花淡出并重置亲密与 18 分钟冷却。
        let collect_input = GiftTickInput {
            cursor_pos: gift_pos + Vec2::new(20.0, 0.0),
            ..base_input
        };
        let collect_out = engine.tick(&collect_input, 0.016);
        assert_eq!(collect_out.just_collected, Some(3));
        assert!(collect_out.gift.active);
        assert!(collect_out.gift.collected);
        assert!((collect_out.gift.sparkle_secs - GIFT_SPARKLE_SECS).abs() < 1e-4);
        assert!((engine.mood().affection - GIFT_POST_COLLECT_AFFECTION).abs() < 1e-4);
        assert!((engine.spawn_cooldown_remaining() - GIFT_COOLDOWN_SECS).abs() < 1e-4);

        // 撒花期间重复触发不二次发放奖励。
        assert_eq!(engine.try_collect_at(gift_pos, true, 1.0), None);
        let mid_sparkle = engine.tick(&base_input, 0.6);
        assert!(mid_sparkle.gift.active);
        assert!(mid_sparkle.gift.collected);
        assert!(mid_sparkle.gift.sparkle_secs > 0.5);

        // 1.2s 撒花结束后彻底隐藏。
        let end_sparkle = engine.tick(&base_input, 0.65);
        assert!(!end_sparkle.gift.active);
        assert!(!end_sparkle.gift.collected);
        assert_eq!(end_sparkle.gift.sparkle_secs, 0.0);

        // 即使立即再次把心情拉满，18 分钟冷却未过前绝不刷屏再出礼盒。
        engine.apply_boost(MoodBoostKind::FocusComplete, 3.0);
        let blocked_out = engine.tick(&base_input, 60.0);
        assert!(!blocked_out.just_spawned);
        assert!(!blocked_out.gift.active);
        assert!(engine.spawn_cooldown_remaining() > 1000.0);

        // 冷却彻底结束后，再度满足高亲密/高舒适即可再次放出新礼盒。
        engine.tick(&base_input, GIFT_COOLDOWN_SECS);
        engine.apply_boost(MoodBoostKind::FocusComplete, 3.0);
        let respawn_out = engine.tick(&base_input, 0.1);
        assert!(respawn_out.just_spawned);
        assert!(respawn_out.gift.active);
        assert_eq!(respawn_out.gift.reward_fish, 3);
    }
}
