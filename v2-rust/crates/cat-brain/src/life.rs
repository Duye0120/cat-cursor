//! 自主生活循环、全套窗口物理与 3D 猫窝交互状态机（纯 Rust，仅依赖 `glam::Vec2` 与标准库）。
//!
//! 严格遵循 CatCursor 第一性原则（像一只真正的猫）：
//! - **单一专注**：追鼠/玩具激活/被拎起时让位，原地动作不横漂，穿越/躲猫猫必走空间小猫洞；
//! - **自然节律**：所有冷却与休息时长均为性格加权随机区间，告别死板闹钟倒计时；
//! - **意图前摇**：自主去任务栏/窗沿前先原地打哈欠伸懒腰（高冷主子为轻拍告别），期间摸头可心软留下来；
//! - **安静收纳铁律**：`quiet_pinned = true` 入窝的猫对移鼠/晃鼠/超时/3 分钟欢迎绝对免疫；
//! - **全套窗口物理**：顶沿磁吸、顶空 `22..68 * scale` 3D 液态麻薯压扁与 `duang` 回弹、
//!   `<22 * scale` 或最大化 2D 纸片掉落 + 右下角小天使复活、高速横甩抛物线 `FlingBite`、高空跌落炸毛。

use glam::Vec2;

// =========================================================================
// 核心物理与节奏常量（与 v1 C# CatOverlayForm / WindowAnchorTracker 1:1 对齐）
// =========================================================================

/// 窗口顶边开始触发液态麻薯压扁的垂直净空基准（乘 `scale`）。
pub const HEADROOM_NORMAL: f32 = 68.0;
/// 窗口顶边触发极端压扁成 2D 纸片的垂直净空基准（乘 `scale`）。
pub const HEADROOM_CRUSH_LINE: f32 = 22.0;
/// 液态麻薯触发 `LiquidPancake` 彩蛋的压缩比门槛。
pub const LIQUID_EGG_THRESHOLD: f32 = 0.45;
/// 液态麻薯触发强制鼠标穿透的阈值。
pub const LIQUID_PASS_THROUGH_THRESHOLD: f32 = 0.08;
/// 极端压扁成纸片 Game Over 的冷却秒数。
pub const CRUSH_COOLDOWN_SECS: f32 = 10.0;

/// 窗口中速拖走踩空阈值（px/s）。
pub const WINDOW_DETACH_SPEED_THRESHOLD: f32 = 900.0;
/// 窗口猛甩触发报复彩蛋 `FlingBite` 阈值（px/s）。
pub const WINDOW_FLING_SPEED_THRESHOLD: f32 = 1650.0;
/// 猛甩短窗净拖动位移防抖门槛（px）。
pub const WINDOW_FLING_MIN_NET_DRAG_PX: f32 = 60.0;
/// 猛甩/高空跌落报复彩蛋冷却秒数。
pub const WINDOW_FLING_COOLDOWN_SECS: f32 = 14.0;
/// 窗口向上顶弹触发 `WindowPopUp` 速度阈值（px/s）。
pub const WINDOW_POPUP_SPEED_THRESHOLD: f32 = 520.0;

/// 持续打字后礼貌前往窗沿/任务栏的阈值（秒）。
pub const SUSTAINED_TYPING_PERCH_SECS: f32 = 5.5;
/// 打字活跃保鲜窗口（秒）。
pub const TYPING_ACTIVE_WINDOW_SECS: f32 = 2.2;
/// 3 分钟离座回归迎接阈值（秒）。
pub const WELCOME_AWAY_THRESHOLD_SECS: f32 = 180.0;
/// 回归迎接冷却秒数（秒）。
pub const WELCOME_COOLDOWN_SECS: f32 = 180.0;

/// 入窝后由揣手趴平滑转入躺卧睡眠的延迟（秒）。
pub const BED_LOAF_TO_SLEEP_SECS: f32 = 18.0;
/// 躺卧过渡到深睡的时长（秒）。
pub const BED_LIE_TO_SLEEP_SECS: f32 = 1.6;
/// 空间小猫洞短距跳跃与传送的临界距离（乘 `scale`）。
pub const PORTAL_HOP_DIST_THRESHOLD: f32 = 260.0;
/// 空间小猫洞钻入时长（秒）。
pub const PORTAL_DIVE_DUR_SECS: f32 = 0.36;
/// 空间小猫洞短暂隐身停顿（秒）。
pub const PORTAL_VANISH_DUR_SECS: f32 = 0.08;
/// 空间小猫洞弹出时长（秒）。
pub const PORTAL_POP_DUR_SECS: f32 = 0.42;
/// 侧边躲猫猫钻入猫洞时长（秒）。
pub const PEEK_PORTAL_DUR_SECS: f32 = 0.38;
/// 侧边躲猫猫钻入后的短暂隐身停顿（秒）。
pub const PEEK_VANISH_PAUSE_SECS: f32 = 0.10;
/// 侧边躲猫猫未发现缩回时长（秒）。
pub const PEEK_RETRACT_DUR_SECS: f32 = 0.20;
/// 侧边躲猫猫被鼠标靠近抓包距离（乘 `scale`）。
pub const PEEK_CAUGHT_DIST: f32 = 145.0;

const DEFAULT_SEED: u64 = 0xCA75_11FE_B007_2026;
const CAT_HALF_W: f32 = 38.0;
const CAT_TOP_MARGIN: f32 = 42.0;
const CAT_BOTTOM_MARGIN: f32 = 36.0;
const TASKBAR_REST_OFFSET: f32 = 34.0;
const WINDOW_LEDGE_OFFSET: f32 = 16.0;
const PORTAL_MAX_SINK: f32 = 92.0;
const GRAVITY_FLING: f32 = 2100.0;
const GRAVITY_FALL: f32 = 2150.0;
const LIQUID_SPRING_K: f32 = 210.0;
const LIQUID_SPRING_DAMP: f32 = 16.5;
const MIN_SAFE_CURSOR_OFFSET: f32 = 35.0;

// =========================================================================
// 基础几何与性格配置
// =========================================================================

/// 平台无关的工作区矩形（逻辑像素）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LifeRect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl LifeRect {
    pub const fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub fn width(self) -> f32 {
        (self.right - self.left).max(0.0)
    }

    pub fn height(self) -> f32 {
        (self.bottom - self.top).max(0.0)
    }

    pub fn is_valid(self) -> bool {
        self.right > self.left && self.bottom > self.top
    }

    pub fn contains(self, p: Vec2) -> bool {
        p.x >= self.left && p.x <= self.right && p.y >= self.top && p.y <= self.bottom
    }
}

impl Default for LifeRect {
    fn default() -> Self {
        Self::new(0.0, 0.0, 1920.0, 1040.0)
    }
}

/// 性格原型（影响自主休息、玩耍意愿、高冷告别动作与猫窝时长）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LifePersonality {
    #[default]
    Curious,
    Clingy,
    Aloof,
    Lazy,
    Chaotic,
}

/// 自主性格权重配置。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LifePersonalityWeights {
    pub personality: LifePersonality,
    /// 自主离开去休息的倾向（`0.2..=2.0`，越高越容易主动去窗沿/任务栏/猫窝）。
    pub rest_drive: f32,
    /// 自主玩耍与躲猫猫意愿（`0.2..=2.0`）。
    pub play_drive: f32,
    /// 被打扰/高空跌落的记仇报复倾向（`0.0..=1.5`）。
    pub sass_drive: f32,
}

impl Default for LifePersonalityWeights {
    fn default() -> Self {
        Self {
            personality: LifePersonality::Curious,
            rest_drive: 1.0,
            play_drive: 1.0,
            sass_drive: 1.0,
        }
    }
}

// =========================================================================
// 状态机阶段与子阶段枚举
// =========================================================================

/// 休息目的地类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestTarget {
    Taskbar,
    WindowLedge,
    CatBed { slot: usize },
}

/// 空间小猫洞穿越阶段。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortalHopPhase {
    /// 原地打开猫洞并向下沉入。
    DiveIn,
    /// 短暂隐身停顿（完成瞬移，绝不横穿视线）。
    VanishPause,
    /// 在目标点打开猫洞并向上弹出。
    PopOut,
}

/// 侧边躲猫猫所在屏幕边缘。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeekSide {
    Left,
    Right,
}

/// 侧边躲猫猫 5 拍阶段。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeekabooPhase {
    /// 原地钻入空间猫洞并短暂隐身。
    DiveIn,
    /// 侧身从屏幕边缘探出耳朵、眼睛与小爪子，目光追踪光标。
    Peeking,
    /// 被光标靠近抓包，嗖地缩回边缘躲藏。
    CaughtHide,
    /// 害羞地二次探出半只耳朵偷看。
    ShySecondPeek,
    /// 缩回边缘并从底部空间猫洞（优先猫窝旁）弹出。
    RetractAndPortalOut,
}

/// 2D 纸片 Game Over 与小天使复活阶段。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaperCrushPhase {
    /// Beat 1（0.25s）：汤姆杰瑞式摊平纸片定格。
    Freeze,
    /// Beat 2（0.62s）：落叶式左右摇曳纸片飘落。
    FlutterFall,
    /// Beat 3（0.45s）：奶油噗噜烟雾 + GAME OVER 提示。
    CreamBoom,
    /// Beat 4（1.10s）：短暂留白后于右下角顶着天使光环跳起复活。
    AngelRevive,
}

/// 高速横甩报复 / 高空跌落生气阶段。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlingPhase {
    /// 抛物线空中扑腾飞落。
    Airborne,
    /// 落地蹲伏 + 飞机耳瞪向罪魁祸首光标。
    LandCrouch,
    /// 飞机耳高速冲向光标。
    AngryDash,
    /// 冲到光标外沿回头轻咬一口（不篡改光标）。
    Bite,
    /// 傲娇小步撤回安全距离。
    Retreat,
    /// 轻哼一声放弃追咬（打字时或光标离开屏幕）。
    GiveUpHuff,
}

/// 离座 3 分钟回归迎接阶段。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WelcomePhase {
    /// Beat 1（1.05s）：竖耳伸大懒腰。
    StretchWake,
    /// Beat 2（≤1.8s）：轻快小跑到光标安全距离（`115 * scale`）。
    TrotToCursor,
    /// Beat 3（1.35s）：端坐温柔慢眨眼 + 小爱心。
    SlowBlinkHeart,
}

/// 自主生活与窗口物理主状态。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LifeMode {
    Normal,
    /// 打哈欠伸懒腰前摇（高冷主子为轻拍告别），期间摸头可心软取消留下来。
    RestTelegraph {
        target: RestTarget,
        farewell_swat: bool,
        remaining: f32,
        duration: f32,
    },
    /// 斜向慢悠悠漫步前往任务栏/窗沿/猫窝，禁止 90° 垂直电梯式下冲。
    StrollToRest {
        target: RestTarget,
        target_pos: Vec2,
        walk_speed: f32,
    },
    /// 窗沿趴卧 / 陪打字。
    PerchedWindow {
        rest_elapsed: f32,
        rest_budget: f32,
        nap_budget: f32,
        sleeping: bool,
        anchored_hop_y: f32,
        anchored_hop_vy: f32,
    },
    /// 任务栏边缘休息。
    PerchedTaskbar {
        rest_elapsed: f32,
        rest_budget: f32,
        nap_budget: f32,
        sleeping: bool,
    },
    /// 入窝状态：`WindowPeek` 揣手趴 -> 18s 后平滑 `LieDown`/`Sleep`；
    /// `quiet_pinned = true` 时免疫移鼠/晃鼠/超时/3 分钟欢迎误踢出！
    InCatBed {
        slot: usize,
        quiet_pinned: bool,
        inside_secs: f32,
        happy_timer: f32,
    },
    /// 空间小猫洞穿越（进窗/出窗/任务栏远距转移，绝不横穿视线）。
    PortalHop {
        phase: PortalHopPhase,
        target: RestTarget,
        target_pos: Vec2,
        start_pos: Vec2,
        timer: f32,
        duration: f32,
        portal_open: f32,
        cat_sink: f32,
    },
    /// 经空间小猫洞出入的侧边探头躲猫猫。
    EdgePeekaboo {
        side: PeekSide,
        phase: PeekabooPhase,
        timer: f32,
        duration: f32,
        peek_y: f32,
        start_pos: Vec2,
        return_pos: Vec2,
        needs_retract: bool,
        retract_from_x: f32,
        portal_pop_started: bool,
    },
    /// 窗口顶空 `22..68 * scale` 3D 液态麻薯压扁与松开 `duang` 回弹。
    LiquidSqueeze { melt_amount: f32 },
    /// 顶空 `<22 * scale` 或最大化变 2D 纸片 Game Over 掉落 + 右下角小天使复活。
    PaperCrush {
        phase: PaperCrushPhase,
        timer: f32,
        start_pos: Vec2,
        boom_pos: Vec2,
        revive_pos: Vec2,
    },
    /// 高速横甩抛物线落地 + 飞机耳回头轻咬一口（亦复用为高空跌落生气炸毛）。
    FlingBite {
        phase: FlingPhase,
        timer: f32,
        start_pos: Vec2,
        retreat_pos: Vec2,
        retreat_retries: u8,
        bite_yaw_deg: f32,
        angry_drop: bool,
    },
    /// 离座 `>= 180s` 回归大懒腰 + 温柔慢眨眼（严格跳过 `quiet_pinned` 窝内猫）。
    WelcomeBack {
        phase: WelcomePhase,
        timer: f32,
        target_pos: Vec2,
    },
    /// 快速划鼠驱赶或点「专注待机」后跑到角落/任务栏趴下待机，不再打扰光标；
    /// 再次点击「召回」或摸头即可立刻回来陪伴。
    CornerShoo {
        corner_pos: Vec2,
        remaining: f32,
    },
}

/// 彩蛋发现触发事件（与 v1 命名 1:1 对齐）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LifeEggTrigger {
    WindowMagnet,
    WindowPopUp,
    LiquidPancake,
    PaperGameOver,
    FlingBite,
    PortalHop,
    CatBoxPlay,
    EdgePeekaboo,
}

/// 给渲染/动画层的轻量姿态提示。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LifePoseHint {
    #[default]
    None,
    Idle,
    Sit,
    Walk,
    Run,
    PounceCrouch,
    PounceLeap,
    Stretch,
    WakeUp,
    WindowPeek,
    LieDown,
    Sleep,
    FarewellSwat,
    SlowBlinkHeart,
    FlingAirborne,
    FlingLandCrouch,
    FlingAngryDash,
    FlingBite,
    PaperFlat,
    PaperBoom,
}

/// 给音频层的轻量音效提示。
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum LifeSoundCue {
    #[default]
    None,
    Meow {
        volume: f32,
    },
    Purr,
    SoftThud,
    PortalWhoosh,
    AngelChime,
}

// =========================================================================
// 输入快照与输出指令
// =========================================================================

/// 窗口顶沿锚定与挤压状态快照。
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WindowAnchorInput {
    /// 当前是否锚定在某个窗口顶沿。
    pub anchored: bool,
    /// 窗口顶沿与工作区顶部的垂直净空（像素，未缩放，如 `work_area.top` 之上时为 `<= 0`）。
    pub headroom_px: Option<f32>,
    /// 当前锚定窗口是否被最大化。
    pub maximized: bool,
    /// 锚定窗口当前水平/垂直速度（px/s）。
    pub window_vel: Vec2,
    /// 锚定窗口本帧位移（px）。
    pub window_delta: Vec2,
    /// 锚定窗口短窗净拖动位移（px，用于猛甩防抖）。
    pub window_net_drag_px: f32,
    /// 本帧是否已由宿主判定窗口脱离/踩空。
    pub detached: bool,
    /// 本帧是否已由宿主判定发生猛甩（若为 `false`，状态机亦会依据速度与位移阈值自判）。
    pub flung: bool,
    /// 本帧是否已由宿主判定发生向上顶弹。
    pub popped_up: bool,
    /// 本帧磁吸松手刚落到窗沿（触发 `WindowMagnet`）。
    pub just_magnet_snapped: bool,
    /// 锚定窗口水平可活动范围（可选，用于双猫/夹紧）。
    pub ledge_min_x: Option<f32>,
    pub ledge_max_x: Option<f32>,
}

/// 3D 猫窝几何快照。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CatBedInput {
    pub enabled: bool,
    pub center: Vec2,
    pub width: f32,
    /// 当前可用槽位坐标（单窝传 1 项，双窝传 2 项）。
    pub slot_positions: [Option<Vec2>; 2],
    /// 各槽位是否已被同伴猫占用。
    pub slot_occupied: [bool; 2],
    /// 是否正在靠近猫窝磁吸区（例如拎起悬停在猫窝上方）。
    pub magnet_hover: bool,
    /// 本帧松手触发了磁吸安静收纳到指定槽位。
    pub magnet_drop_slot: Option<usize>,
    /// 本帧用户轻点猫窝（空窝招猫 / 有猫逗乐）。
    pub bed_poked: bool,
}

impl Default for CatBedInput {
    fn default() -> Self {
        Self {
            enabled: false,
            center: Vec2::new(1500.0, 990.0),
            width: 140.0,
            slot_positions: [None, None],
            slot_occupied: [false, false],
            magnet_hover: false,
            magnet_drop_slot: None,
            bed_poked: false,
        }
    }
}

/// 每帧输入到 `CatLifeMachine::tick` 的只读快照。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LifeTickInput {
    pub cat_pos: Vec2,
    pub cat_vel: Vec2,
    pub scale: f32,
    pub work_area: LifeRect,
    pub personality: LifePersonalityWeights,

    pub cursor_pos: Vec2,
    pub cursor_move_delta: f32,
    pub cursor_speed: f32,
    pub any_input_event: bool,
    /// 光标是否处于猫头/身体可轻抚区域（仅外延 `10~15px`）。
    pub petting_head: bool,
    /// 本帧是否有主动交互（点击/滚轮等）打断休息。
    pub user_clicked_cat: bool,

    /// 是否正在打字（或刚敲完键处于活跃窗口）。
    pub is_typing: bool,
    /// 距离上次按键经过的秒数。
    pub time_since_last_key: f32,
    /// 连续打字累计时长（可选外部输入；若传入 `None`，由状态机内部累计）。
    pub continuous_typing_secs: Option<f32>,

    /// 当前是否正被拎起。
    pub is_carried: bool,
    /// 本帧是否刚从空中落地。
    pub just_landed: bool,
    /// 落地前的最大落差高度（px，用于判断是否高空跌落生气炸毛）。
    pub drop_height_px: f32,
    /// 外部显式注入的横甩初速（px/s，例如宿主在松手/甩窗瞬间传入）。
    pub fling_launch_vel: Option<Vec2>,

    /// 是否启用自主去窗沿/任务栏休息。
    pub perch_enabled: bool,
    /// 可用的前景悬浮窗口停靠点（有值时优先窗沿，否则回落任务栏）。
    pub suggested_window_perch: Option<Vec2>,

    /// 窗口顶沿锚定与顶空/猛甩输入。
    pub window: WindowAnchorInput,
    /// 3D 猫窝几何与磁吸输入。
    pub cat_bed: CatBedInput,

    /// 当前是否有全屏游戏/视频运行。
    pub fullscreen_app: bool,
    /// 当前是否有活跃玩具（逗猫棒/激光笔/毛线球/拔河鱼等），激活时自主生活让位。
    pub toy_active: bool,
    /// 宿主当前是否正在常规追鼠移动中。
    pub is_chasing_cursor: bool,
    /// 宿主当前是否处于地面空闲状态（允许触发自主休息/猫窝/躲猫猫）。
    pub is_ground_idle: bool,
    /// 本只猫当前是否已经安静空闲了多久（秒）。
    pub cat_idle_secs: f32,
    /// 是否允许快速划鼠驱赶到角落待机（关闭时绝不因划鼠触发驱赶）。
    pub shoo_enabled: bool,
    /// 本帧是否收到快速划鼠驱赶触发边沿（由 `UtilityBrain` 或宿主手势检测提供）。
    pub shoo_triggered: bool,
    /// 真实全局键鼠空闲秒数（如 Win32 `GetLastInputInfo`；传 `0.0` 时由状态机内部累计）。
    pub global_input_idle_secs: f32,
    /// 距离上次真实有效按键经过的秒数（传 `f32::INFINITY` 时回落使用 `time_since_last_key`）。
    pub last_valid_key_age_secs: f32,
    /// 当前推荐窗沿的目标窗口句柄（赴窗途中用于跨帧校验窗口有效性）。
    pub target_window_hwnd: Option<isize>,
    /// 赴窗目标窗口的实时矩形（存在时赴窗途中每帧实时跟踪窗口移动，保留原相对水平偏移）。
    pub target_window_rect: Option<LifeRect>,
    /// 赴窗目标窗口当前是否仍然有效可达（失效时自动安全回退到当前屏猫窝或任务栏）。
    pub window_target_valid: bool,
    /// 若为双猫中的副猫，给予轻微错开偏移避免重叠。
    pub is_secondary_cat: bool,
}

impl Default for LifeTickInput {
    fn default() -> Self {
        Self {
            cat_pos: Vec2::new(600.0, 900.0),
            cat_vel: Vec2::ZERO,
            scale: 1.0,
            work_area: LifeRect::default(),
            personality: LifePersonalityWeights::default(),
            cursor_pos: Vec2::new(520.0, 860.0),
            cursor_move_delta: 0.0,
            cursor_speed: 0.0,
            any_input_event: false,
            petting_head: false,
            user_clicked_cat: false,
            is_typing: false,
            time_since_last_key: 99.0,
            continuous_typing_secs: None,
            is_carried: false,
            just_landed: false,
            drop_height_px: 0.0,
            fling_launch_vel: None,
            perch_enabled: true,
            suggested_window_perch: None,
            window: WindowAnchorInput::default(),
            cat_bed: CatBedInput::default(),
            fullscreen_app: false,
            toy_active: false,
            is_chasing_cursor: false,
            is_ground_idle: true,
            cat_idle_secs: 0.0,
            shoo_enabled: true,
            shoo_triggered: false,
            global_input_idle_secs: 0.0,
            last_valid_key_age_secs: f32::INFINITY,
            target_window_hwnd: None,
            target_window_rect: None,
            window_target_valid: true,
            is_secondary_cat: false,
        }
    }
}

/// `CatLifeMachine::tick` 每帧输出的状态与渲染/事件指令。
#[derive(Debug, Clone, PartialEq)]
pub struct LifeTickOutput {
    /// 当前是否由自主生活/窗口物理状态机接管本帧位置与姿态。
    pub owns_cat: bool,
    /// 当前子状态快照。
    pub mode: LifeMode,
    /// 目标姿态提示。
    pub pose_hint: LifePoseHint,
    /// 位置覆写（`Some` 时宿主应将猫置入该坐标）。
    pub position_override: Option<Vec2>,
    /// 本帧位移覆写（仅在不直接覆写绝对坐标时提供参考，如速度推力）。
    pub velocity_override: Option<Vec2>,
    /// 目标朝向偏航角提示（度）。
    pub target_yaw_deg: Option<f32>,
    /// 侧边躲猫猫机身旋转角度提示（度）。
    pub body_rot_deg: f32,
    /// 空间小猫洞开合度（`0.0..=1.0`，微过冲允许略大于 `1.0`）。
    pub portal_open: f32,
    /// 空间小猫洞内猫咪下沉距离（px，已乘 `scale`）。
    pub cat_sink: f32,
    /// 空间小猫洞是否正在渲染中。
    pub portal_active: bool,
    /// 空间小猫洞中心坐标（`Some` 时渲染器在该点绘制传送门）。
    pub portal_pos: Option<Vec2>,
    /// 猫咪本体是否可见（全屏自动隐身或猫洞隐身停顿期为 `false`）。
    pub cat_visible: bool,
    /// 液态麻薯压扁与 `duang` 回弹视觉量（`-0.22..=1.0`）。
    pub liquid_melt: f32,
    /// 2D 纸片压扁渲染标志。
    pub flat_paper: bool,
    /// 纸片飘落翻转进度（`0.0..=1.0`）。
    pub paper_flutter_u: f32,
    /// 奶油烟雾 + GAME OVER 提示激活标志。
    pub paper_boom_active: bool,
    /// 小天使光环剩余时长提示（`> 0.0` 时渲染光环）。
    pub angel_halo_timer: f32,
    /// 生气炸毛/飞机耳提示。
    pub angry_puff: bool,
    /// 落地挤压回弹脉冲（供渲染器瞬时施加 squash）。
    pub land_squash: f32,
    /// 温柔慢眨眼 + 小爱心提示。
    pub slow_blink_heart: bool,
    /// 猫窝磁吸高亮提示。
    pub bed_magnet_highlight: bool,
    /// 本帧强制鼠标穿透（液态挤压、纸片掉落、穿越、躲猫猫、横甩报复、入窝）。
    pub force_click_through: bool,
    /// 本帧是否需要通知宿主立即释放当前窗口顶沿锚点（纸片压扁/猛甩/小猫洞/离开窗沿等）。
    pub should_detach_anchor: bool,
    /// 本帧待触发的彩蛋发现列表。
    pub egg_triggers: Vec<LifeEggTrigger>,
    /// 本帧待播放的音效提示。
    pub sound_cue: LifeSoundCue,
}

impl Default for LifeTickOutput {
    fn default() -> Self {
        Self {
            owns_cat: false,
            mode: LifeMode::Normal,
            pose_hint: LifePoseHint::None,
            position_override: None,
            velocity_override: None,
            target_yaw_deg: None,
            body_rot_deg: 0.0,
            portal_open: 0.0,
            cat_sink: 0.0,
            portal_active: false,
            portal_pos: None,
            cat_visible: true,
            liquid_melt: 0.0,
            flat_paper: false,
            paper_flutter_u: 0.0,
            paper_boom_active: false,
            angel_halo_timer: 0.0,
            angry_puff: false,
            land_squash: 0.0,
            slow_blink_heart: false,
            bed_magnet_highlight: false,
            force_click_through: false,
            should_detach_anchor: false,
            egg_triggers: Vec::new(),
            sound_cue: LifeSoundCue::None,
        }
    }
}

// =========================================================================
// 主状态机实现
// =========================================================================

/// 平台无关的自主生活循环、窗口物理与 3D 猫窝交互状态机。
#[derive(Debug, Clone)]
pub struct CatLifeMachine {
    rng_state: u64,
    mode: LifeMode,

    // 自主生活与打字节律计时器
    awake_session_secs: f32,
    awake_play_budget: f32,
    perch_idle_budget: f32,
    wake_grace_secs: f32,
    sustained_typing_secs: f32,
    box_cooldown: f32,
    peekaboo_cooldown: f32,

    // 赴窗目标窗口与工作区追踪
    travel_target_hwnd: Option<isize>,
    travel_work_area: Option<LifeRect>,
    travel_window_offset_ratio: f32,
    travel_window_y_offset: Option<f32>,

    // 3 分钟离座回归迎接
    global_idle_secs: f32,
    away_pending_welcome: bool,
    welcome_cooldown: f32,

    // 液态麻薯二阶弹簧与极端压扁冷却
    squeeze_target: f32,
    squeeze_visual: f32,
    squeeze_vel: f32,
    liquid_egg_emitted: bool,
    crush_cooldown: f32,
    halo_timer: f32,
    skip_high_drop_angry: bool,

    // 横甩/高空报复速度状态与冷却
    fling_cooldown: f32,
    fling_vel: Vec2,

    // 窗口上冲弹跳内部状态
    prev_anchor_up_speed: f32,
    popup_egg_emitted: bool,

    // 单帧触发缓存
    pending_eggs: Vec<LifeEggTrigger>,
    pending_sound: LifeSoundCue,
    pending_land_squash: f32,
    pending_detach_anchor: bool,
    facing_x: f32,
}

impl Default for CatLifeMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl CatLifeMachine {
    /// 使用默认种子创建状态机。
    pub fn new() -> Self {
        Self::with_seed(DEFAULT_SEED)
    }

    /// 使用指定种子创建可复现的状态机（方便单元测试与回放）。
    pub fn with_seed(seed: u64) -> Self {
        let mut m = Self {
            rng_state: if seed == 0 { DEFAULT_SEED } else { seed },
            mode: LifeMode::Normal,
            awake_session_secs: 0.0,
            awake_play_budget: 0.0,
            perch_idle_budget: 0.0,
            wake_grace_secs: 0.0,
            sustained_typing_secs: 0.0,
            box_cooldown: 0.0,
            peekaboo_cooldown: 0.0,
            travel_target_hwnd: None,
            travel_work_area: None,
            travel_window_offset_ratio: 0.5,
            travel_window_y_offset: None,
            global_idle_secs: 0.0,
            away_pending_welcome: false,
            welcome_cooldown: 0.0,
            squeeze_target: 0.0,
            squeeze_visual: 0.0,
            squeeze_vel: 0.0,
            liquid_egg_emitted: false,
            crush_cooldown: 0.0,
            halo_timer: 0.0,
            skip_high_drop_angry: false,
            fling_cooldown: 0.0,
            fling_vel: Vec2::ZERO,
            prev_anchor_up_speed: 0.0,
            popup_egg_emitted: false,
            pending_eggs: Vec::with_capacity(4),
            pending_sound: LifeSoundCue::None,
            pending_land_squash: 0.0,
            pending_detach_anchor: false,
            facing_x: 1.0,
        };
        let def = LifePersonalityWeights::default();
        m.reroll_budgets(def);
        m.box_cooldown = m.roll_box_cooldown(def);
        m.peekaboo_cooldown = m.roll_peekaboo_cooldown(true, def);
        m
    }

    /// 返回当前所处的自主生活主状态。
    pub fn mode(&self) -> LifeMode {
        self.mode
    }

    /// 返回当前是否处于安静收纳入窝状态（对移鼠/晃鼠/3 分钟欢迎绝对免疫）。
    pub fn is_quiet_pinned(&self) -> bool {
        matches!(
            self.mode,
            LifeMode::InCatBed {
                quiet_pinned: true,
                ..
            }
        )
    }

    /// 查询当前累计的持续打字时长（秒）。
    pub fn sustained_typing_secs(&self) -> f32 {
        self.sustained_typing_secs
    }

    /// 查询当前全局离座空闲时长（秒）。
    pub fn global_idle_secs(&self) -> f32 {
        self.global_idle_secs
    }

    /// 查询当前剩余的猛甩报复冷却（秒）。
    pub fn fling_cooldown(&self) -> f32 {
        self.fling_cooldown
    }

    /// 查询当前剩余的纸片 Game Over 冷却（秒）。
    pub fn crush_cooldown(&self) -> f32 {
        self.crush_cooldown
    }

    /// 返回当前是否处于驱赶 / 专注待机角落模式（供设置页 `in_corner_shoo` 真实回显）。
    pub fn is_in_corner_shoo(&self) -> bool {
        matches!(self.mode, LifeMode::CornerShoo { .. })
    }

    /// 返回当前是否处于自主待机/自娱玩耍状态（供设置页 `in_self_play` 真实回显）。
    pub fn is_in_self_play(&self) -> bool {
        matches!(
            self.mode,
            LifeMode::PerchedWindow { .. }
                | LifeMode::PerchedTaskbar { .. }
                | LifeMode::EdgePeekaboo { .. }
                | LifeMode::InCatBed {
                    quiet_pinned: false,
                    ..
                }
        )
    }

    /// 返回当前已入窝或正在准备/前往猫窝预占的席位索引，防止双猫抢占同一席位。
    pub fn reserved_bed_slot(&self) -> Option<usize> {
        match self.mode {
            LifeMode::InCatBed { slot, .. }
            | LifeMode::RestTelegraph {
                target: RestTarget::CatBed { slot },
                ..
            }
            | LifeMode::StrollToRest {
                target: RestTarget::CatBed { slot },
                ..
            }
            | LifeMode::PortalHop {
                target: RestTarget::CatBed { slot },
                ..
            } => Some(slot),
            _ => None,
        }
    }

    /// 重新分配当前已占或预占的猫窝席位（供双猫切回单猫时平滑迁移席位）。
    pub fn reassign_bed_slot(&mut self, new_slot: usize) {
        match &mut self.mode {
            LifeMode::InCatBed { slot, .. }
            | LifeMode::RestTelegraph {
                target: RestTarget::CatBed { slot },
                ..
            }
            | LifeMode::StrollToRest {
                target: RestTarget::CatBed { slot },
                ..
            }
            | LifeMode::PortalHop {
                target: RestTarget::CatBed { slot },
                ..
            } => {
                *slot = new_slot;
            }
            _ => {}
        }
    }

    /// 查询赴窗途中锁定的目标窗口句柄。
    pub fn travel_target_hwnd(&self) -> Option<isize> {
        self.travel_target_hwnd
    }

    /// 查询赴窗途中锁定的所属显示器工作区。
    pub fn travel_work_area(&self) -> Option<LifeRect> {
        self.travel_work_area
    }

    /// 手动触发「专注待机」：小猫懂事地跑到屏幕右下角/任务栏趴下待机，不再打扰光标；
    /// 再次点击「召回」或摸头即可立刻回来陪伴。
    pub fn trigger_corner_standby(&mut self, work_area: LifeRect, scale: f32) {
        if matches!(self.mode, LifeMode::PaperCrush { .. }) {
            return;
        }
        if matches!(
            self.mode,
            LifeMode::PerchedWindow { .. } | LifeMode::LiquidSqueeze { .. }
        ) {
            self.pending_detach_anchor = true;
        }
        self.reset_transient_physics();
        self.clear_travel_target_tracking();
        let wa = if work_area.is_valid() {
            work_area
        } else {
            LifeRect::default()
        };
        let s = sanitize_scale(scale);
        let corner_pos = compute_corner_standby_spot(wa, s, true);
        self.mode = LifeMode::CornerShoo {
            corner_pos,
            remaining: f32::INFINITY,
        };
        self.pending_sound = LifeSoundCue::Meow { volume: 0.40 };
    }

    /// 从「专注待机 / 驱赶角落」或自主待机态立刻召回陪伴（绝不绕过 `quiet_pinned` 窝内收纳）。
    pub fn recall_from_standby(&mut self, personality: LifePersonalityWeights) {
        match self.mode {
            LifeMode::CornerShoo { .. }
            | LifeMode::PerchedTaskbar { .. }
            | LifeMode::RestTelegraph { .. }
            | LifeMode::StrollToRest { .. }
            | LifeMode::EdgePeekaboo { .. }
            | LifeMode::InCatBed {
                quiet_pinned: false,
                ..
            } => {
                self.mode = LifeMode::Normal;
                self.reset_rest_accumulators(personality);
                self.pending_land_squash = 0.22;
                self.pending_sound = LifeSoundCue::Meow { volume: 0.45 };
            }
            LifeMode::PerchedWindow { .. } | LifeMode::LiquidSqueeze { .. } => {
                self.reset_transient_physics();
                self.mode = LifeMode::Normal;
                self.reset_rest_accumulators(personality);
                self.pending_detach_anchor = true;
                self.pending_land_squash = 0.22;
                self.pending_sound = LifeSoundCue::Meow { volume: 0.45 };
            }
            _ => {}
        }
    }

    /// 手动磁吸落窗或自由落体自然落窗时调用：立即切入 `LifeMode::PerchedWindow`
    /// 并初始化 `rest_budget` / `nap_budget`，确保窗口上推颠跳与顶空压扁立即生效。
    pub fn enter_window_perch(&mut self, personality: LifePersonalityWeights) {
        if matches!(
            self.mode,
            LifeMode::PaperCrush { .. } | LifeMode::FlingBite { .. }
        ) {
            return;
        }
        self.reset_transient_physics();
        self.awake_session_secs = 0.0;
        self.sustained_typing_secs = 0.0;
        self.clear_travel_target_tracking();
        self.mode = LifeMode::PerchedWindow {
            rest_elapsed: 0.0,
            rest_budget: self.roll_perch_rest_budget(personality),
            nap_budget: self.roll_perch_nap_budget(personality),
            sleeping: false,
            anchored_hop_y: 0.0,
            anchored_hop_vy: 0.0,
        };
    }

    /// 当用户关闭 `window_perch_enabled` 时调用：若当前在 `PerchedWindow`（或窗沿液态挤压）
    /// 或正在前往 `RestTarget::WindowLedge`，立即取消赴窗路线并退回 `Normal`，
    /// 返回 `true` 提示宿主脱锚并触发自然自由落体。
    pub fn on_window_perch_disabled(&mut self, personality: LifePersonalityWeights) -> bool {
        let affected = matches!(
            self.mode,
            LifeMode::PerchedWindow { .. }
                | LifeMode::LiquidSqueeze { .. }
                | LifeMode::RestTelegraph {
                    target: RestTarget::WindowLedge,
                    ..
                }
                | LifeMode::StrollToRest {
                    target: RestTarget::WindowLedge,
                    ..
                }
                | LifeMode::PortalHop {
                    target: RestTarget::WindowLedge,
                    ..
                }
        );
        if affected {
            self.reset_transient_physics();
            self.mode = LifeMode::Normal;
            self.reset_rest_accumulators(personality);
            self.pending_detach_anchor = true;
        }
        affected
    }

    /// 精准消气（供猫条哄开心调用）：仅退出 `FlingBite` 生气追咬，绝不洗掉其他任何状态。
    pub fn clear_anger_only(&mut self) {
        if matches!(self.mode, LifeMode::FlingBite { .. }) {
            self.fling_vel = Vec2::ZERO;
            self.mode = LifeMode::Normal;
            self.pending_sound = LifeSoundCue::Purr;
        }
    }

    /// 显式将猫安静收纳进 3D 猫窝（一键收纳或磁吸放入）。
    ///
    /// 进入后 `quiet_pinned = true`，免疫移鼠、晃鼠、自动离窝超时与 3 分钟回归迎接。
    pub fn pin_into_cat_bed(&mut self, slot: usize) {
        if matches!(
            self.mode,
            LifeMode::PerchedWindow { .. } | LifeMode::LiquidSqueeze { .. }
        ) {
            self.pending_detach_anchor = true;
        }
        self.reset_transient_physics();
        self.clear_travel_target_tracking();
        self.mode = LifeMode::InCatBed {
            slot,
            quiet_pinned: true,
            inside_secs: 0.0,
            happy_timer: 0.0,
        };
        self.pending_land_squash = 0.28;
        self.pending_eggs.push(LifeEggTrigger::CatBoxPlay);
    }

    /// 显式取消猫窝占位或赴窝途中的预占状态（覆盖 `InCatBed` 与赴窝 `RestTelegraph` / `StrollToRest` / `PortalHop`）。
    /// 返回 `true` 表示确实释放了猫窝占位或赴窝预占。
    pub fn cancel_bed_reservation(&mut self, personality: LifePersonalityWeights) -> bool {
        match self.mode {
            LifeMode::InCatBed { .. } => {
                self.mode = LifeMode::Normal;
                self.reset_rest_accumulators(personality);
                self.box_cooldown = self.roll_box_cooldown(personality);
                self.pending_land_squash = 0.25;
                self.pending_sound = LifeSoundCue::Meow { volume: 0.45 };
                true
            }
            LifeMode::RestTelegraph {
                target: RestTarget::CatBed { .. },
                ..
            }
            | LifeMode::StrollToRest {
                target: RestTarget::CatBed { .. },
                ..
            }
            | LifeMode::PortalHop {
                target: RestTarget::CatBed { .. },
                ..
            } => {
                self.reset_transient_physics();
                self.mode = LifeMode::Normal;
                self.reset_rest_accumulators(personality);
                self.box_cooldown = self.roll_box_cooldown(personality);
                true
            }
            _ => false,
        }
    }

    /// 显式唤醒或叫出猫窝内的猫（同时取消赴窝途中的预占，唯一可释放 `quiet_pinned` 的常规出口之一）。
    pub fn wake_from_bed(&mut self, personality: LifePersonalityWeights) {
        let _ = self.cancel_bed_reservation(personality);
    }

    /// 显式触发一次侧边躲猫猫（便于测试或彩蛋菜单触发）。
    pub fn trigger_edge_peekaboo(&mut self, start_pos: Vec2, work_area: LifeRect, scale: f32) {
        let s = sanitize_scale(scale);
        let side = if self.next_unit_f32() < 0.5 {
            PeekSide::Left
        } else {
            PeekSide::Right
        };
        let peek_y = work_area.top + work_area.height() * self.roll_range(0.30, 0.68);
        let duration = self.roll_range(3.5, 6.0);
        let return_pos = compute_peek_return_spot(work_area, s, None, self.next_unit_f32());
        self.mode = LifeMode::EdgePeekaboo {
            side,
            phase: PeekabooPhase::DiveIn,
            timer: 0.0,
            duration,
            peek_y,
            start_pos,
            return_pos,
            needs_retract: false,
            retract_from_x: start_pos.x,
            portal_pop_started: false,
        };
        self.pending_eggs.push(LifeEggTrigger::PortalHop);
        self.pending_sound = LifeSoundCue::PortalWhoosh;
    }

    /// 显式重置全部自主状态与窗口瞬态（暂停/切换皮肤/显示器丢失时调用）。
    pub fn reset_all(&mut self, personality: LifePersonalityWeights) {
        if matches!(
            self.mode,
            LifeMode::PerchedWindow { .. } | LifeMode::LiquidSqueeze { .. }
        ) {
            self.pending_detach_anchor = true;
        }
        self.reset_transient_physics();
        self.clear_travel_target_tracking();
        self.mode = LifeMode::Normal;
        self.awake_session_secs = 0.0;
        self.wake_grace_secs = 0.0;
        self.sustained_typing_secs = 0.0;
        self.global_idle_secs = 0.0;
        self.away_pending_welcome = false;
        self.reroll_budgets(personality);
        self.box_cooldown = self.roll_box_cooldown(personality);
        self.peekaboo_cooldown = self.roll_peekaboo_cooldown(true, personality);
    }

    /// 推进一帧自主生活循环、窗口物理与猫窝交互。
    pub fn tick(&mut self, dt: f32, input: &LifeTickInput) -> LifeTickOutput {
        let dt = if dt.is_finite() && dt > 0.0 {
            dt.min(0.25)
        } else {
            0.0
        };
        let s = sanitize_scale(input.scale);
        let wa = if input.work_area.is_valid() {
            input.work_area
        } else {
            LifeRect::default()
        };

        let mut out = LifeTickOutput::default();
        self.flush_pending(&mut out);

        // 冷却计时器独立衰减（即便全屏或玩具期也避免死锁）。
        if self.crush_cooldown > 0.0 {
            self.crush_cooldown = (self.crush_cooldown - dt).max(0.0);
        }
        if self.fling_cooldown > 0.0 {
            self.fling_cooldown = (self.fling_cooldown - dt).max(0.0);
        }
        if self.welcome_cooldown > 0.0 {
            self.welcome_cooldown = (self.welcome_cooldown - dt).max(0.0);
        }
        if self.halo_timer > 0.0 {
            self.halo_timer = (self.halo_timer - dt).max(0.0);
        }
        if self.box_cooldown > 0.0 {
            self.box_cooldown = (self.box_cooldown - dt).max(0.0);
        }
        if self.peekaboo_cooldown > 0.0 {
            self.peekaboo_cooldown = (self.peekaboo_cooldown - dt).max(0.0);
        }
        if self.wake_grace_secs > 0.0 {
            self.wake_grace_secs = (self.wake_grace_secs - dt).max(0.0);
        }

        // 1. 全屏游戏/视频自动隐身：不抢焦点、不误触发自主动画，保留 quiet_pinned 入窝与 CornerShoo 待机。
        if input.fullscreen_app {
            if matches!(
                self.mode,
                LifeMode::EdgePeekaboo { .. }
                    | LifeMode::PortalHop { .. }
                    | LifeMode::RestTelegraph { .. }
                    | LifeMode::StrollToRest { .. }
                    | LifeMode::WelcomeBack { .. }
            ) {
                self.mode = LifeMode::Normal;
            }
            out.cat_visible = false;
            out.force_click_through = true;
            out.mode = self.mode;
            return out;
        }

        // 2. 猫窝磁吸高亮提示（拎起悬停在猫窝上方）。
        out.bed_magnet_highlight = input.is_carried && input.cat_bed.enabled && input.cat_bed.magnet_hover;

        // 3. 磁吸安静收纳到猫窝（最高优先级，仅次于纸片压扁）。
        if !matches!(self.mode, LifeMode::PaperCrush { .. }) {
            if let Some(slot) = input.cat_bed.magnet_drop_slot {
                if input.cat_bed.enabled {
                    let seat_pos = input
                        .cat_bed
                        .slot_positions
                        .get(slot)
                        .and_then(|v| *v)
                        .unwrap_or(input.cat_bed.center);
                    self.pin_into_cat_bed(slot);
                    self.flush_pending(&mut out);
                    out.owns_cat = true;
                    out.mode = self.mode;
                    out.pose_hint = LifePoseHint::WindowPeek;
                    out.position_override = Some(seat_pos);
                    out.force_click_through = false;
                    return out;
                }
            }
        }

        // 4. 活跃玩具优先：遵循单一专注，自主生活立即让位（不打断 2D 纸片 Game Over 复活）。
        if input.toy_active && !matches!(self.mode, LifeMode::PaperCrush { .. }) {
            if matches!(
                self.mode,
                LifeMode::PerchedWindow { .. } | LifeMode::LiquidSqueeze { .. }
            ) {
                out.should_detach_anchor = true;
            }
            if !matches!(self.mode, LifeMode::Normal) {
                self.reset_transient_physics();
                self.clear_travel_target_tracking();
                self.mode = LifeMode::Normal;
            }
            self.sustained_typing_secs = 0.0;
            out.mode = self.mode;
            return out;
        }

        // 5. 推进 3 分钟离座回归迎接协调器（严格跳过 quiet_pinned 窝内猫！）。
        self.update_welcome_coordinator(dt, input);

        // 6. 顶空压扁、窗口猛甩、向上顶弹与纸片复活等高优先级窗口物理。
        if self.check_high_priority_physics(dt, s, wa, input, &mut out) {
            self.step_liquid_spring(dt);
            out.liquid_melt = self.squeeze_visual;
            out.angel_halo_timer = self.halo_timer;
            if self.is_squeezed_pass_through() {
                out.force_click_through = true;
            }
            self.flush_pending(&mut out);
            out.mode = self.mode;
            return out;
        }

        // 7. 正在被拎起时，暂停自主生活但不丢失状态（离开猫窝/休息/专注待机状态时清场）。
        if input.is_carried {
            if matches!(
                self.mode,
                LifeMode::PerchedWindow { .. } | LifeMode::LiquidSqueeze { .. }
            ) {
                out.should_detach_anchor = true;
            }
            if matches!(
                self.mode,
                LifeMode::RestTelegraph { .. }
                    | LifeMode::StrollToRest { .. }
                    | LifeMode::PerchedWindow { .. }
                    | LifeMode::PerchedTaskbar { .. }
                    | LifeMode::InCatBed { .. }
                    | LifeMode::WelcomeBack { .. }
                    | LifeMode::EdgePeekaboo { .. }
                    | LifeMode::CornerShoo { .. }
            ) {
                self.mode = LifeMode::Normal;
                self.reset_rest_accumulators(input.personality);
            }
            self.squeeze_target = 0.0;
            self.step_liquid_spring(dt);
            out.liquid_melt = self.squeeze_visual;
            out.angel_halo_timer = self.halo_timer;
            out.mode = self.mode;
            return out;
        }

        // 7b. 快速划鼠驱赶（仅在 `shoo_enabled == true` 且非高优物理/安静收纳态时生效）。
        if input.shoo_enabled
            && input.shoo_triggered
            && !matches!(
                self.mode,
                LifeMode::PaperCrush { .. }
                    | LifeMode::FlingBite { .. }
                    | LifeMode::InCatBed {
                        quiet_pinned: true,
                        ..
                    }
                    | LifeMode::CornerShoo { .. }
            )
        {
            if input.window.anchored
                || matches!(
                    self.mode,
                    LifeMode::PerchedWindow { .. } | LifeMode::LiquidSqueeze { .. }
                )
            {
                out.should_detach_anchor = true;
            }
            self.reset_transient_physics();
            self.clear_travel_target_tracking();
            let mid_x = 0.5 * (wa.left + wa.right);
            let prefer_right = input.cursor_pos.x < mid_x;
            let corner_pos = compute_corner_standby_spot(wa, s, prefer_right);
            let remaining = self.roll_shoo_standby_duration(input.personality);
            self.mode = LifeMode::CornerShoo {
                corner_pos,
                remaining,
            };
            self.pending_sound = LifeSoundCue::Meow { volume: 0.42 };
        }

        // 8. 推进当前状态机分支。
        match self.mode {
            LifeMode::PaperCrush { .. } => {
                self.step_paper_crush(dt, s, wa, input, &mut out);
            }
            LifeMode::FlingBite { .. } => {
                self.step_fling_bite(dt, s, wa, input, &mut out);
            }
            LifeMode::LiquidSqueeze { .. } => {
                self.step_liquid_squeeze_mode(dt, s, input, &mut out);
            }
            LifeMode::PortalHop { .. } => {
                self.step_portal_hop(dt, s, wa, input, &mut out);
            }
            LifeMode::EdgePeekaboo { .. } => {
                self.step_edge_peekaboo(dt, s, wa, input, &mut out);
            }
            LifeMode::InCatBed { .. } => {
                self.step_in_cat_bed(dt, s, wa, input, &mut out);
            }
            LifeMode::WelcomeBack { .. } => {
                self.step_welcome_back(dt, s, wa, input, &mut out);
            }
            LifeMode::CornerShoo { .. } => {
                self.step_corner_shoo(dt, s, wa, input, &mut out);
            }
            LifeMode::RestTelegraph { .. } => {
                self.step_rest_telegraph(dt, s, wa, input, &mut out);
            }
            LifeMode::StrollToRest { .. } => {
                self.step_stroll_to_rest(dt, s, wa, input, &mut out);
            }
            LifeMode::PerchedWindow { .. } => {
                self.step_perched_window(dt, s, wa, input, &mut out);
            }
            LifeMode::PerchedTaskbar { .. } => {
                self.step_perched_taskbar(dt, s, wa, input, &mut out);
            }
            LifeMode::Normal => {
                self.step_normal(dt, s, wa, input, &mut out);
            }
        }

        // 9. 更新液态麻薯二阶回弹弹簧（非压扁状态下也会自然完成 duang 回弹）。
        self.step_liquid_spring(dt);
        out.liquid_melt = self.squeeze_visual;
        out.angel_halo_timer = self.halo_timer;
        if self.is_squeezed_pass_through() {
            out.force_click_through = true;
        }
        self.flush_pending(&mut out);
        out.mode = self.mode;
        out
    }

    // ---------------------------------------------------------------------
    // 高优先级窗口物理：纸片压扁 / 液态麻薯 / 横甩 / 高空跌落 / 顶弹
    // ---------------------------------------------------------------------

    fn check_high_priority_physics(
        &mut self,
        dt: f32,
        s: f32,
        wa: LifeRect,
        input: &LifeTickInput,
        out: &mut LifeTickOutput,
    ) -> bool {
        // 纸片掉落与小天使复活不可被其他物理打断。
        if matches!(self.mode, LifeMode::PaperCrush { .. }) {
            out.should_detach_anchor = true;
            self.step_paper_crush(dt, s, wa, input, out);
            return true;
        }

        // 高速横甩/跌落报复由单一物理路径接管，屏蔽旧窗口锚定干扰。
        if matches!(self.mode, LifeMode::FlingBite { .. }) {
            out.should_detach_anchor = true;
            self.step_fling_bite(dt, s, wa, input, out);
            return true;
        }

        // 外部显式注入的横甩初速（最高优先级的猛甩入口）。
        if let Some(launch_vel) = input.fling_launch_vel {
            if launch_vel.is_finite() && self.fling_cooldown <= 0.0 {
                out.should_detach_anchor = true;
                self.enter_fling_airborne(input.cat_pos, launch_vel, s, input.is_secondary_cat);
                self.step_fling_bite(dt, s, wa, input, out);
                return true;
            }
        }

        // 高空跌落生气炸毛（落差 > 半屏高度）。
        if input.just_landed
            && !self.skip_high_drop_angry
            && input.drop_height_px > wa.height() * 0.5
            && self.fling_cooldown <= 0.0
            && !matches!(
                self.mode,
                LifeMode::FlingBite { .. }
                    | LifeMode::InCatBed { .. }
                    | LifeMode::CornerShoo { .. }
            )
        {
            self.enter_high_drop_angry(input.cat_pos, input);
            self.step_fling_bite(dt, s, wa, input, out);
            return true;
        }
        if input.just_landed {
            self.skip_high_drop_angry = false;
        }

        // 若当前锚定在窗口顶沿，执行顶空三档判定、向上顶弹与猛甩检测。
        if input.window.anchored {
            if input.window.just_magnet_snapped {
                self.pending_eggs.push(LifeEggTrigger::WindowMagnet);
            }

            // 极端压扁：< 22 * scale 或窗口最大化 -> 2D 纸片 Game Over！
            let in_crush_zone = input.window.maximized
                || input
                    .window
                    .headroom_px
                    .map(|gap| gap < HEADROOM_CRUSH_LINE * s)
                    .unwrap_or(false);
            if in_crush_zone {
                out.should_detach_anchor = true;
                self.trigger_paper_crush(input.cat_pos, wa, s);
                if matches!(self.mode, LifeMode::PaperCrush { .. }) {
                    self.step_paper_crush(dt, s, wa, input, out);
                } else {
                    // 冷却期降级：平稳脱离而不触发高空生气。
                    self.mode = LifeMode::Normal;
                    self.reset_rest_accumulators(input.personality);
                    out.force_click_through = true;
                }
                return true;
            }

            // 猛甩窗口：宿主显式标志 或 速度 >= 1650 px/s 且短窗净位移 >= 60 px。
            let win_speed = input.window.window_vel.length();
            let self_flung = win_speed >= WINDOW_FLING_SPEED_THRESHOLD
                && input.window.window_net_drag_px >= WINDOW_FLING_MIN_NET_DRAG_PX;
            if (input.window.flung || self_flung) && self.fling_cooldown <= 0.0 {
                out.should_detach_anchor = true;
                self.enter_fling_airborne(
                    input.cat_pos,
                    input.window.window_vel,
                    s,
                    input.is_secondary_cat,
                );
                self.step_fling_bite(dt, s, wa, input, out);
                return true;
            }

            // 窗口向上顶弹（PopUp）。
            let safe_dt = dt.max(0.001);
            let win_up_speed = (-input.window.window_vel.y)
                .max(-input.window.window_delta.y / safe_dt)
                .max(0.0);
            let sudden_stop_pop = self.prev_anchor_up_speed >= 380.0 * s
                && (win_up_speed < self.prev_anchor_up_speed * 0.45
                    || input.window.window_delta.y.abs() < 1.0);
            if input.window.popped_up || sudden_stop_pop {
                if !self.popup_egg_emitted {
                    self.popup_egg_emitted = true;
                    self.pending_eggs.push(LifeEggTrigger::WindowPopUp);
                }
                if let LifeMode::PerchedWindow {
                    anchored_hop_vy, ..
                } = &mut self.mode
                {
                    let pop_spd = (self.prev_anchor_up_speed.max(win_up_speed) * 0.45)
                        .clamp(160.0 * s, 440.0 * s);
                    if *anchored_hop_vy >= -1.0 {
                        *anchored_hop_vy = -pop_spd;
                    }
                }
            } else {
                self.popup_egg_emitted = false;
            }
            self.prev_anchor_up_speed =
                win_up_speed.max(self.prev_anchor_up_speed * (-14.0 * safe_dt).exp());

            // 液态麻薯压扁：顶空落在 [22 * scale, 68 * scale)（且未脱锚）。
            if !input.window.detached {
                if let Some(gap) = input.window.headroom_px {
                    if gap < HEADROOM_NORMAL * s && gap >= HEADROOM_CRUSH_LINE * s {
                        let denom = ((HEADROOM_NORMAL - HEADROOM_CRUSH_LINE) * s).max(1.0);
                        let ratio = ((HEADROOM_NORMAL * s - gap) / denom).clamp(0.0, 1.0);
                        self.squeeze_target = ratio;
                        if ratio >= LIQUID_EGG_THRESHOLD && !self.liquid_egg_emitted {
                            self.liquid_egg_emitted = true;
                            self.pending_eggs.push(LifeEggTrigger::LiquidPancake);
                        }
                        if !matches!(
                            self.mode,
                            LifeMode::FlingBite { .. } | LifeMode::InCatBed { .. }
                        ) {
                            self.mode = LifeMode::LiquidSqueeze {
                                melt_amount: self.squeeze_visual.max(ratio),
                            };
                            out.owns_cat = true;
                            out.pose_hint = LifePoseHint::WindowPeek;
                            out.force_click_through = true;
                            return true;
                        }
                    } else {
                        self.squeeze_target = 0.0;
                        self.liquid_egg_emitted = false;
                    }
                } else {
                    self.squeeze_target = 0.0;
                    self.liquid_egg_emitted = false;
                }
            }
        } else {
            // 宿主在猛甩瞬间可能已同步释放锚点（anchored=false, flung=true），仍由单一路径接管。
            if input.window.flung && self.fling_cooldown <= 0.0 {
                out.should_detach_anchor = true;
                self.enter_fling_airborne(
                    input.cat_pos,
                    input.window.window_vel,
                    s,
                    input.is_secondary_cat,
                );
                self.step_fling_bite(dt, s, wa, input, out);
                return true;
            }
            self.squeeze_target = 0.0;
            self.liquid_egg_emitted = false;
            self.prev_anchor_up_speed = 0.0;
            self.popup_egg_emitted = false;
        }

        // [P1-17] 独立于 `if input.window.anchored` 之外执行脱锚状态清理，
        // 确保窗口脱钩/踩空后绝不卡死在 `PerchedWindow` 或 `LiquidSqueeze`！
        if input.window.detached {
            self.squeeze_target = 0.0;
            self.liquid_egg_emitted = false;
            self.prev_anchor_up_speed = 0.0;
            self.popup_egg_emitted = false;
            if matches!(
                self.mode,
                LifeMode::PerchedWindow { .. } | LifeMode::LiquidSqueeze { .. }
            ) {
                self.mode = LifeMode::Normal;
                self.reset_rest_accumulators(input.personality);
                out.should_detach_anchor = true;
            }
            return false;
        }

        false
    }

    fn step_liquid_spring(&mut self, dt: f32) {
        if matches!(self.mode, LifeMode::PaperCrush { .. }) {
            return;
        }
        let accel = LIQUID_SPRING_K * (self.squeeze_target - self.squeeze_visual)
            - LIQUID_SPRING_DAMP * self.squeeze_vel;
        self.squeeze_vel += accel * dt;
        self.squeeze_visual = (self.squeeze_visual + self.squeeze_vel * dt).clamp(-0.22, 1.0);
        if self.squeeze_target <= 0.001
            && self.squeeze_visual.abs() < 0.002
            && self.squeeze_vel.abs() < 0.01
        {
            self.squeeze_visual = 0.0;
            self.squeeze_vel = 0.0;
        }
    }

    fn is_squeezed_pass_through(&self) -> bool {
        let eff = if self.squeeze_target > self.squeeze_visual {
            self.squeeze_visual.max(self.squeeze_target * 0.92)
        } else {
            self.squeeze_visual
        };
        self.squeeze_target > LIQUID_PASS_THROUGH_THRESHOLD || eff > LIQUID_PASS_THROUGH_THRESHOLD
    }

    fn step_liquid_squeeze_mode(
        &mut self,
        _dt: f32,
        _s: f32,
        input: &LifeTickInput,
        out: &mut LifeTickOutput,
    ) {
        out.owns_cat = true;
        out.pose_hint = LifePoseHint::WindowPeek;
        out.force_click_through = true;

        // 顶空恢复且弹簧 duang 回弹落稳后，自动回到 Normal（或继续在窗沿休息）。
        if self.squeeze_target <= 0.001 && self.squeeze_visual.abs() < 0.01 && self.squeeze_vel.abs() < 0.05 {
            if input.window.anchored {
                self.mode = LifeMode::PerchedWindow {
                    rest_elapsed: 0.0,
                    rest_budget: self.roll_perch_rest_budget(input.personality),
                    nap_budget: self.roll_perch_nap_budget(input.personality),
                    sleeping: false,
                    anchored_hop_y: 0.0,
                    anchored_hop_vy: 0.0,
                };
            } else {
                self.mode = LifeMode::Normal;
            }
        } else {
            self.mode = LifeMode::LiquidSqueeze {
                melt_amount: self.squeeze_visual,
            };
        }
    }

    fn trigger_paper_crush(&mut self, cat_pos: Vec2, wa: LifeRect, s: f32) {
        self.squeeze_target = 0.0;
        self.squeeze_visual = 0.0;
        self.squeeze_vel = 0.0;
        self.liquid_egg_emitted = false;
        self.sustained_typing_secs = 0.0;

        if self.crush_cooldown > 0.0 {
            self.skip_high_drop_angry = true;
            self.mode = LifeMode::Normal;
            return;
        }

        self.crush_cooldown = CRUSH_COOLDOWN_SECS;
        let start_pos = Vec2::new(cat_pos.x, cat_pos.y.max(wa.top + 26.0 * s));
        self.mode = LifeMode::PaperCrush {
            phase: PaperCrushPhase::Freeze,
            timer: 0.0,
            start_pos,
            boom_pos: start_pos,
            revive_pos: start_pos,
        };
        self.pending_eggs.push(LifeEggTrigger::PaperGameOver);
        self.pending_sound = LifeSoundCue::Meow { volume: 0.45 };
    }

    fn step_paper_crush(
        &mut self,
        dt: f32,
        s: f32,
        wa: LifeRect,
        input: &LifeTickInput,
        out: &mut LifeTickOutput,
    ) {
        let (mut phase, mut timer, start_pos, mut boom_pos, mut revive_pos) = match self.mode {
            LifeMode::PaperCrush {
                phase,
                timer,
                start_pos,
                boom_pos,
                revive_pos,
            } => (phase, timer, start_pos, boom_pos, revive_pos),
            _ => return,
        };

        let half_w = CAT_HALF_W * s;
        let min_x = wa.left + half_w;
        let max_x = (wa.right - half_w).max(min_x);
        let revive_offset_x = if input.is_secondary_cat {
            -58.0 * s
        } else {
            0.0
        };
        let phase_off = if input.is_secondary_cat { 0.55 } else { 0.0 };

        timer += dt;
        out.owns_cat = true;
        out.force_click_through = true;
        out.should_detach_anchor = true;

        match phase {
            PaperCrushPhase::Freeze => {
                out.position_override = Some(start_pos);
                out.pose_hint = LifePoseHint::PaperFlat;
                out.flat_paper = true;
                if timer >= 0.25 {
                    phase = PaperCrushPhase::FlutterFall;
                    timer = 0.0;
                }
            }
            PaperCrushPhase::FlutterFall => {
                let u = (timer / 0.62).clamp(0.0, 1.0);
                let max_fall_y = wa.bottom - CAT_BOTTOM_MARGIN * s;
                let x = (start_pos.x
                    + (u * core::f32::consts::PI * 2.5 + phase_off).sin() * 34.0 * s)
                    .clamp(min_x, max_x);
                let y = (start_pos.y + u * 125.0 * s).min(max_fall_y);
                let pos = Vec2::new(x, y);
                out.position_override = Some(pos);
                out.pose_hint = LifePoseHint::PaperFlat;
                out.flat_paper = true;
                out.paper_flutter_u = u;
                if timer >= 0.62 {
                    boom_pos = pos;
                    phase = PaperCrushPhase::CreamBoom;
                    timer = 0.0;
                    out.paper_boom_active = true;
                }
            }
            PaperCrushPhase::CreamBoom => {
                out.position_override = Some(boom_pos);
                out.pose_hint = LifePoseHint::PaperBoom;
                out.paper_boom_active = true;
                if timer >= 0.45 {
                    revive_pos = Vec2::new(
                        (wa.right - 95.0 * s + revive_offset_x).clamp(min_x, max_x),
                        wa.bottom - TASKBAR_REST_OFFSET * s,
                    );
                    phase = PaperCrushPhase::AngelRevive;
                    timer = 0.0;
                    out.cat_visible = false;
                }
            }
            PaperCrushPhase::AngelRevive => {
                out.position_override = Some(revive_pos);
                out.pose_hint = LifePoseHint::Idle;
                let prev_t = timer - dt;
                if timer >= 0.45 && prev_t < 0.45 {
                    self.halo_timer = 1.65;
                    self.pending_sound = LifeSoundCue::AngelChime;
                }
                out.cat_visible = timer >= 0.45;
                if timer >= 1.10 {
                    self.mode = LifeMode::Normal;
                    self.reset_rest_accumulators(input.personality);
                    self.pending_land_squash = 0.34;
                    out.land_squash = 0.34;
                    out.cat_visible = true;
                    return;
                }
            }
        }

        self.mode = LifeMode::PaperCrush {
            phase,
            timer,
            start_pos,
            boom_pos,
            revive_pos,
        };
    }

    fn enter_fling_airborne(
        &mut self,
        start_pos: Vec2,
        win_vel: Vec2,
        s: f32,
        is_secondary_cat: bool,
    ) {
        self.squeeze_target = 0.0;
        self.sustained_typing_secs = 0.0;
        self.fling_cooldown = WINDOW_FLING_COOLDOWN_SECS;

        let mut vx = (win_vel.x * 0.60).clamp(-1100.0 * s, 1100.0 * s);
        if vx.abs() < 140.0 * s {
            vx = if self.facing_x >= 0.0 {
                180.0 * s
            } else {
                -180.0 * s
            };
        }
        let mut vy = (win_vel.y * 0.35).clamp(-320.0 * s, 120.0 * s) - 520.0 * s;

        if is_secondary_cat {
            // 双猫同甩轻微 ±7° 扇形散开，避免像复制人重合。
            let angle_rad = 0.122_f32;
            let (sa, ca) = angle_rad.sin_cos();
            let nvx = vx * ca - vy * sa;
            let nvy = vx * sa + vy * ca;
            vx = nvx;
            vy = nvy;
        }

        self.fling_vel = Vec2::new(vx, vy);
        self.mode = LifeMode::FlingBite {
            phase: FlingPhase::Airborne,
            timer: 0.0,
            start_pos,
            retreat_pos: start_pos,
            retreat_retries: 0,
            bite_yaw_deg: 0.0,
            angry_drop: false,
        };
        self.pending_sound = LifeSoundCue::Meow { volume: 0.62 };
    }

    fn enter_high_drop_angry(&mut self, cat_pos: Vec2, input: &LifeTickInput) {
        self.squeeze_target = 0.0;
        self.sustained_typing_secs = 0.0;
        self.fling_cooldown = WINDOW_FLING_COOLDOWN_SECS;
        self.fling_vel = Vec2::ZERO;
        self.pending_land_squash = 1.0;

        let quiet_huff = effective_key_age(input) < 1.2 && input.cursor_speed < 60.0;
        self.mode = LifeMode::FlingBite {
            phase: if quiet_huff {
                FlingPhase::GiveUpHuff
            } else {
                FlingPhase::LandCrouch
            },
            timer: if quiet_huff { 0.60 } else { 0.24 },
            start_pos: cat_pos,
            retreat_pos: cat_pos,
            retreat_retries: 0,
            bite_yaw_deg: 0.0,
            angry_drop: true,
        };
        self.pending_sound = LifeSoundCue::Meow { volume: 0.68 };
    }

    fn step_fling_bite(
        &mut self,
        dt: f32,
        s: f32,
        wa: LifeRect,
        input: &LifeTickInput,
        out: &mut LifeTickOutput,
    ) {
        let (
            mut phase,
            mut timer,
            start_pos,
            mut retreat_pos,
            mut retreat_retries,
            mut bite_yaw_deg,
            angry_drop,
        ) = match self.mode {
            LifeMode::FlingBite {
                phase,
                timer,
                start_pos,
                retreat_pos,
                retreat_retries,
                bite_yaw_deg,
                angry_drop,
            } => (
                phase,
                timer,
                start_pos,
                retreat_pos,
                retreat_retries,
                bite_yaw_deg,
                angry_drop,
            ),
            _ => return,
        };

        let half_w = CAT_HALF_W * s;
        let min_x = wa.left + half_w;
        let max_x = (wa.right - half_w).max(min_x);
        let min_y = wa.top + CAT_TOP_MARGIN * s;
        let floor_y = (wa.bottom - TASKBAR_REST_OFFSET * s).max(min_y);

        let cursor_vis = input.cursor_pos + Vec2::new(10.0, 12.0);
        let min_safe_dist = MIN_SAFE_CURSOR_OFFSET * s + 29.0;
        let mouse_in_wa = wa.contains(input.cursor_pos);

        let mut pos = input.cat_pos;
        out.owns_cat = true;
        out.force_click_through = true;
        out.angry_puff = true;

        match phase {
            FlingPhase::Airborne => {
                self.fling_vel.y += GRAVITY_FLING * s * dt;
                self.fling_vel.x *= (-0.55 * dt).exp();
                pos += self.fling_vel * dt;
                if pos.x < min_x {
                    pos.x = min_x;
                    self.fling_vel.x = self.fling_vel.x.abs() * 0.45;
                } else if pos.x > max_x {
                    pos.x = max_x;
                    self.fling_vel.x = -self.fling_vel.x.abs() * 0.45;
                }
                if pos.y < min_y {
                    pos.y = min_y;
                    self.fling_vel.y = self.fling_vel.y.abs() * 0.35;
                }
                out.position_override = Some(pos);
                out.velocity_override = Some(self.fling_vel);
                out.target_yaw_deg = Some((self.fling_vel.x * 0.055).clamp(-45.0, 45.0));
                out.pose_hint = LifePoseHint::FlingAirborne;

                if pos.y >= floor_y && self.fling_vel.y >= 0.0 {
                    pos.y = floor_y;
                    self.fling_vel = Vec2::ZERO;
                    out.position_override = Some(pos);
                    out.velocity_override = Some(Vec2::ZERO);
                    out.land_squash = 0.95;
                    self.pending_sound = LifeSoundCue::SoftThud;
                    phase = FlingPhase::LandCrouch;
                    timer = 0.22;
                }
            }
            FlingPhase::LandCrouch => {
                self.fling_vel = Vec2::ZERO;
                out.velocity_override = Some(Vec2::ZERO);
                out.pose_hint = LifePoseHint::FlingLandCrouch;
                out.target_yaw_deg =
                    Some(((cursor_vis.x - pos.x) / (140.0 * s).max(1.0) * 32.0).clamp(-32.0, 32.0));
                if (cursor_vis.x - pos.x).abs() > 10.0 {
                    self.facing_x = if cursor_vis.x >= pos.x { 1.0 } else { -1.0 };
                }
                timer -= dt;
                if timer <= 0.0 {
                    if !mouse_in_wa {
                        phase = FlingPhase::GiveUpHuff;
                        timer = 0.26;
                    } else {
                        phase = FlingPhase::AngryDash;
                        timer = 2.0;
                    }
                }
            }
            FlingPhase::AngryDash => {
                timer -= dt;
                let delta = Vec2::new(cursor_vis.x - pos.x, cursor_vis.y - (pos.y - 2.0 * s));
                let dist = delta.length();
                if !mouse_in_wa || timer <= 0.0 {
                    self.fling_vel = Vec2::ZERO;
                    phase = FlingPhase::GiveUpHuff;
                    timer = 0.26;
                    out.pose_hint = LifePoseHint::FlingLandCrouch;
                } else if dist <= min_safe_dist + 6.0 * s {
                    self.fling_vel = Vec2::ZERO;
                    bite_yaw_deg = delta.x.atan2(delta.y).to_degrees().clamp(-160.0, 160.0);
                    out.target_yaw_deg = Some(bite_yaw_deg);
                    if delta.x.abs() > 6.0 {
                        self.facing_x = if delta.x >= 0.0 { 1.0 } else { -1.0 };
                    }
                    phase = FlingPhase::Bite;
                    timer = 0.42;
                    out.pose_hint = LifePoseHint::FlingBite;
                    if !angry_drop {
                        self.pending_eggs.push(LifeEggTrigger::FlingBite);
                    }
                    self.pending_sound = LifeSoundCue::Meow { volume: 0.78 };
                } else {
                    let dash_spd = (680.0 + dist * 2.4).clamp(680.0, 1180.0) * s;
                    let dir = delta / dist.max(0.001);
                    let blend = 1.0 - (-18.0 * dt).exp();
                    self.fling_vel += (dir * dash_spd - self.fling_vel) * blend;
                    pos.x = (pos.x + self.fling_vel.x * dt).clamp(min_x, max_x);
                    pos.y = (pos.y + self.fling_vel.y * dt).clamp(min_y, floor_y);
                    out.position_override = Some(pos);
                    out.velocity_override = Some(self.fling_vel);
                    out.target_yaw_deg = Some(self.fling_vel.x.atan2(self.fling_vel.y).to_degrees());
                    if self.fling_vel.x.abs() > 20.0 {
                        self.facing_x = if self.fling_vel.x >= 0.0 { 1.0 } else { -1.0 };
                    }
                    out.pose_hint = LifePoseHint::FlingAngryDash;
                }
            }
            FlingPhase::Bite => {
                self.fling_vel = Vec2::ZERO;
                out.velocity_override = Some(Vec2::ZERO);
                out.target_yaw_deg = Some(bite_yaw_deg);
                out.pose_hint = LifePoseHint::FlingBite;
                timer -= dt;
                if timer <= 0.0 {
                    retreat_pos = compute_fling_retreat_target(
                        pos,
                        cursor_vis,
                        self.facing_x,
                        min_safe_dist,
                        s,
                        min_x,
                        max_x,
                        min_y,
                        floor_y,
                    );
                    retreat_retries = 0;
                    phase = FlingPhase::Retreat;
                    timer = 0.44;
                    out.pose_hint = LifePoseHint::Walk;
                }
            }
            FlingPhase::Retreat => {
                timer -= dt;
                let delta = retreat_pos - pos;
                let dist = delta.length();
                if dist <= 6.0 * s || timer <= 0.0 {
                    let live_dist = Vec2::new(pos.x - cursor_vis.x, (pos.y - 2.0 * s) - cursor_vis.y).length();
                    if live_dist < min_safe_dist + 16.0 * s && retreat_retries < 2 {
                        retreat_retries += 1;
                        retreat_pos = compute_fling_retreat_target(
                            pos,
                            cursor_vis,
                            self.facing_x,
                            min_safe_dist,
                            s,
                            min_x,
                            max_x,
                            min_y,
                            floor_y,
                        );
                        timer = 0.28;
                        out.pose_hint = LifePoseHint::Walk;
                    } else {
                        self.fling_vel = Vec2::ZERO;
                        self.mode = LifeMode::Normal;
                        self.reset_rest_accumulators(input.personality);
                        out.pose_hint = LifePoseHint::Idle;
                        out.angry_puff = false;
                        return;
                    }
                } else {
                    let ret_spd = (260.0 + dist * 2.5).clamp(220.0, 520.0) * s;
                    let dir = delta / dist.max(0.001);
                    let blend = 1.0 - (-14.0 * dt).exp();
                    self.fling_vel += (dir * ret_spd - self.fling_vel) * blend;
                    pos.x = (pos.x + self.fling_vel.x * dt).clamp(min_x, max_x);
                    pos.y = (pos.y + self.fling_vel.y * dt).clamp(min_y, floor_y);
                    out.position_override = Some(pos);
                    out.velocity_override = Some(self.fling_vel);
                    out.target_yaw_deg = Some(
                        ((cursor_vis.x - pos.x) / (140.0 * s).max(1.0) * 32.0).clamp(-32.0, 32.0),
                    );
                    out.pose_hint = LifePoseHint::Walk;
                }
            }
            FlingPhase::GiveUpHuff => {
                self.fling_vel = Vec2::ZERO;
                out.velocity_override = Some(Vec2::ZERO);
                out.pose_hint = LifePoseHint::FlingLandCrouch;
                timer -= dt;
                if timer <= 0.0 {
                    self.mode = LifeMode::Normal;
                    self.reset_rest_accumulators(input.personality);
                    out.pose_hint = LifePoseHint::Idle;
                    out.angry_puff = false;
                    return;
                }
            }
        }

        self.mode = LifeMode::FlingBite {
            phase,
            timer,
            start_pos,
            retreat_pos,
            retreat_retries,
            bite_yaw_deg,
            angry_drop,
        };
    }

    // ---------------------------------------------------------------------
    // Normal 常态：持续打字 5.5s 去窗沿、自主休息前摇、自动入窝、躲猫猫
    // ---------------------------------------------------------------------

    fn step_normal(
        &mut self,
        dt: f32,
        s: f32,
        wa: LifeRect,
        input: &LifeTickInput,
        out: &mut LifeTickOutput,
    ) {
        let key_age = effective_key_age(input);
        // 持续打字累计：支持外部传入或内部累计，5.5s 礼貌移步窗沿/任务栏（无打哈欠前摇）。
        if let Some(ext_secs) = input.continuous_typing_secs {
            self.sustained_typing_secs = ext_secs.max(0.0);
        } else if input.is_typing || key_age < TYPING_ACTIVE_WINDOW_SECS {
            self.sustained_typing_secs += dt;
        } else {
            self.sustained_typing_secs = 0.0;
        }

        if input.perch_enabled
            && self.sustained_typing_secs >= SUSTAINED_TYPING_PERCH_SECS
            && !input.is_chasing_cursor
        {
            self.sustained_typing_secs = 0.0;
            let (target, target_pos) = self.pick_rest_destination(wa, s, input, false);
            self.record_travel_target(target, input.target_window_hwnd, wa);
            self.record_travel_window_offset(target, target_pos, input.target_window_rect);
            self.begin_travel_to_rest(target, target_pos, input.cat_pos, s, input.personality);
            self.dispatch_travel_first_frame(dt, s, wa, input, out);
            return;
        }

        // 仅在地面空闲、未追鼠、未摸头时累计清醒玩耍会话并触发自主休息/猫窝/躲猫猫。
        if !input.is_ground_idle || input.is_chasing_cursor || input.petting_head {
            if input.petting_head {
                self.sustained_typing_secs = 0.0;
            }
            return;
        }

        let rest_drive = input.personality.rest_drive.clamp(0.2, 2.0);
        let play_drive = input.personality.play_drive.clamp(0.2, 2.0);
        self.awake_session_secs += dt * rest_drive;

        // 空窝被轻点后附近猫会被温和吸引过去。
        if input.cat_bed.enabled && input.cat_bed.bed_poked {
            if let Some((slot, seat_pos)) = self.find_free_bed_slot(&input.cat_bed) {
                if input.cat_pos.distance(input.cat_bed.center) < 420.0 * s {
                    let target = RestTarget::CatBed { slot };
                    self.record_travel_target(target, None, wa);
                    self.begin_travel_to_rest(
                        target,
                        seat_pos,
                        input.cat_pos,
                        s,
                        input.personality,
                    );
                    self.dispatch_travel_first_frame(dt, s, wa, input, out);
                    return;
                }
            }
        }

        // 自主漫步进 3D 猫窝。
        if input.cat_bed.enabled
            && self.box_cooldown <= 0.0
            && self.wake_grace_secs <= 0.0
            && input.cat_idle_secs > 3.5
        {
            if let Some((slot, _seat_pos)) = self.find_free_bed_slot(&input.cat_bed) {
                if input.cat_pos.distance(input.cat_bed.center) < 680.0 * s {
                    let target = RestTarget::CatBed { slot };
                    self.record_travel_target(target, None, wa);
                    self.begin_rest_telegraph(target, false);
                    self.step_rest_telegraph(dt, s, wa, input, out);
                    return;
                }
            }
            self.box_cooldown = self.roll_box_cooldown(input.personality);
        }

        // 自主去窗沿/任务栏休息（先打哈欠伸懒腰前摇，高冷主子轻拍告别；醒来宽限期内禁止立刻循环回巢）。
        let idle_ready = self.wake_grace_secs <= 0.0 && input.cat_idle_secs >= self.perch_idle_budget;
        let play_done = self.wake_grace_secs <= 0.0 && self.awake_session_secs >= self.awake_play_budget;
        if input.perch_enabled
            && (idle_ready || play_done)
            && key_age >= TYPING_ACTIVE_WINDOW_SECS
        {
            let (target, target_pos) = self.pick_rest_destination(wa, s, input, false);
            if input.cat_pos.distance(target_pos) <= 18.0 * s {
                self.clear_travel_target_tracking();
                self.enter_perched_state(target, input.personality);
            } else {
                let farewell_swat = input.personality.personality == LifePersonality::Aloof
                    && !idle_ready;
                self.record_travel_target(target, input.target_window_hwnd, wa);
                self.record_travel_window_offset(target, target_pos, input.target_window_rect);
                self.begin_rest_telegraph(target, farewell_swat);
                self.step_rest_telegraph(dt, s, wa, input, out);
            }
            return;
        }

        // 稀有侧边躲猫猫（走空间小猫洞出入，绝不横穿屏幕）。
        if self.peekaboo_cooldown <= 0.0 && play_drive > 0.0 {
            self.peekaboo_cooldown = self.roll_peekaboo_cooldown(false, input.personality);
            self.start_edge_peekaboo(input.cat_pos, wa, s, &input.cat_bed);
            self.step_edge_peekaboo(dt, s, wa, input, out);
        }
    }

    fn dispatch_travel_first_frame(
        &mut self,
        dt: f32,
        s: f32,
        wa: LifeRect,
        input: &LifeTickInput,
        out: &mut LifeTickOutput,
    ) {
        match self.mode {
            LifeMode::PortalHop { .. } => self.step_portal_hop(dt, s, wa, input, out),
            LifeMode::StrollToRest { .. } => self.step_stroll_to_rest(dt, s, wa, input, out),
            _ => {}
        }
    }

    // ---------------------------------------------------------------------
    // 打哈欠前摇（摸头心软取消）与斜向漫步 / 空间小猫洞穿越
    // ---------------------------------------------------------------------

    fn begin_rest_telegraph(&mut self, target: RestTarget, farewell_swat: bool) {
        let duration = if farewell_swat {
            self.roll_range(0.72, 0.92)
        } else {
            self.roll_range(1.35, 1.65)
        };
        self.mode = LifeMode::RestTelegraph {
            target,
            farewell_swat,
            remaining: duration,
            duration,
        };
    }

    fn step_rest_telegraph(
        &mut self,
        dt: f32,
        s: f32,
        wa: LifeRect,
        input: &LifeTickInput,
        out: &mut LifeTickOutput,
    ) {
        let (mut target, farewell_swat, mut remaining, duration) = match self.mode {
            LifeMode::RestTelegraph {
                target,
                farewell_swat,
                remaining,
                duration,
            } => (target, farewell_swat, remaining, duration),
            _ => return,
        };

        // 赴窗前摇期间若用户关闭窗沿停靠，立刻取消赴窗并退回 Normal。
        if target == RestTarget::WindowLedge && !input.perch_enabled {
            self.mode = LifeMode::Normal;
            self.reset_rest_accumulators(input.personality);
            out.should_detach_anchor = true;
            return;
        }
        // 赴窗前摇期间若目标窗口失效，安全改道回退当前屏猫窝或任务栏。
        if target == RestTarget::WindowLedge && !input.window_target_valid {
            let (fb_target, _) = self.pick_fallback_rest_destination(wa, s, input);
            target = fb_target;
            self.record_travel_target(target, None, wa);
        }

        out.owns_cat = true;
        out.velocity_override = Some(Vec2::ZERO);
        out.pose_hint = if farewell_swat {
            LifePoseHint::FarewellSwat
        } else {
            LifePoseHint::Stretch
        };

        // 前摇期间被摸头（或主动点击）立刻心软留下来继续陪伴！
        if (input.petting_head && input.cursor_move_delta > 0.5) || input.user_clicked_cat {
            self.mode = LifeMode::Normal;
            self.reset_rest_accumulators(input.personality);
            out.owns_cat = false;
            out.pose_hint = LifePoseHint::WakeUp;
            self.pending_sound = LifeSoundCue::Purr;
            return;
        }

        remaining -= dt;
        if remaining <= 0.0 {
            let (final_target, target_pos) = match target {
                RestTarget::CatBed { slot } => {
                    let pos = input
                        .cat_bed
                        .slot_positions
                        .get(slot)
                        .and_then(|v| *v)
                        .unwrap_or(input.cat_bed.center);
                    (target, pos)
                }
                RestTarget::WindowLedge => {
                    if input.window_target_valid {
                        if let Some(live_rect) = input.target_window_rect.filter(|r| r.is_valid()) {
                            let pos = self.resolve_live_window_target_pos(live_rect, s);
                            (RestTarget::WindowLedge, pos)
                        } else if let Some(pos) = input.suggested_window_perch.filter(|p| p.is_finite()) {
                            (RestTarget::WindowLedge, pos)
                        } else {
                            self.pick_fallback_rest_destination(wa, s, input)
                        }
                    } else {
                        self.pick_fallback_rest_destination(wa, s, input)
                    }
                }
                RestTarget::Taskbar => (
                    RestTarget::Taskbar,
                    self.pick_organic_taskbar_spot(wa, s, input.cat_pos, input.cursor_pos),
                ),
            };
            self.record_travel_target(
                final_target,
                if final_target == RestTarget::WindowLedge {
                    input.target_window_hwnd.or(self.travel_target_hwnd)
                } else {
                    None
                },
                wa,
            );
            self.begin_travel_to_rest(final_target, target_pos, input.cat_pos, s, input.personality);
            self.dispatch_travel_first_frame(dt, s, wa, input, out);
            return;
        }

        self.mode = LifeMode::RestTelegraph {
            target,
            farewell_swat,
            remaining,
            duration,
        };
    }

    fn begin_travel_to_rest(
        &mut self,
        target: RestTarget,
        target_pos: Vec2,
        cat_pos: Vec2,
        s: f32,
        _personality: LifePersonalityWeights,
    ) {
        let dist = cat_pos.distance(target_pos);
        // 远距窗沿/任务栏强制走空间小猫洞，避免横穿屏幕；近中距斜向悠闲漫步。
        if !matches!(target, RestTarget::CatBed { .. }) && dist > PORTAL_HOP_DIST_THRESHOLD * s {
            self.mode = LifeMode::PortalHop {
                phase: PortalHopPhase::DiveIn,
                target,
                target_pos,
                start_pos: cat_pos,
                timer: 0.0,
                duration: PORTAL_DIVE_DUR_SECS,
                portal_open: 0.0,
                cat_sink: 0.0,
            };
            self.pending_eggs.push(LifeEggTrigger::PortalHop);
            self.pending_sound = LifeSoundCue::PortalWhoosh;
        } else {
            let walk_speed = self.roll_range(125.0, 185.0) * s;
            self.mode = LifeMode::StrollToRest {
                target,
                target_pos,
                walk_speed,
            };
        }
    }

    fn step_stroll_to_rest(
        &mut self,
        dt: f32,
        s: f32,
        wa: LifeRect,
        input: &LifeTickInput,
        out: &mut LifeTickOutput,
    ) {
        let (mut target, mut target_pos, walk_speed) = match self.mode {
            LifeMode::StrollToRest {
                target,
                target_pos,
                walk_speed,
            } => (target, target_pos, walk_speed),
            _ => return,
        };

        if input.user_clicked_cat {
            self.mode = LifeMode::Normal;
            self.reset_rest_accumulators(input.personality);
            return;
        }

        // [P1-18 / P1-24 / P1-04] 赴窗途中关闭窗沿停靠立即取消；窗口移动时实时跟踪落点；
        // 目标窗口失效/不可达时自动安全回退到当前屏猫窝或任务栏。
        if target == RestTarget::WindowLedge {
            if !input.perch_enabled {
                self.mode = LifeMode::Normal;
                self.reset_rest_accumulators(input.personality);
                out.should_detach_anchor = true;
                return;
            }
            if input.window_target_valid {
                if let Some(live_rect) = input.target_window_rect.filter(|r| r.is_valid()) {
                    target_pos = self.resolve_live_window_target_pos(live_rect, s);
                    self.mode = LifeMode::StrollToRest {
                        target,
                        target_pos,
                        walk_speed,
                    };
                }
            }
            let out_of_monitor = !wa.contains(target_pos)
                && self.travel_work_area.is_some_and(|orig| !orig.contains(target_pos));
            if !input.window_target_valid || out_of_monitor {
                let (fb_target, fb_pos) = self.pick_fallback_rest_destination(wa, s, input);
                target = fb_target;
                target_pos = fb_pos;
                self.record_travel_target(target, None, wa);
                self.mode = LifeMode::StrollToRest {
                    target,
                    target_pos,
                    walk_speed,
                };
            }
        } else if let RestTarget::CatBed { slot } = target {
            if !input.cat_bed.enabled {
                let (fb_target, fb_pos) = (
                    RestTarget::Taskbar,
                    self.pick_organic_taskbar_spot(wa, s, input.cat_pos, input.cursor_pos),
                );
                target = fb_target;
                target_pos = fb_pos;
                self.record_travel_target(target, None, wa);
                self.mode = LifeMode::StrollToRest {
                    target,
                    target_pos,
                    walk_speed,
                };
            } else if let Some(live_seat) = input.cat_bed.slot_positions.get(slot).and_then(|v| *v) {
                target_pos = live_seat;
                self.mode = LifeMode::StrollToRest {
                    target,
                    target_pos,
                    walk_speed,
                };
            }
        }

        let delta = target_pos - input.cat_pos;
        let dist = delta.length();
        out.owns_cat = true;
        out.pose_hint = LifePoseHint::Walk;

        if dist <= 12.0 * s {
            out.position_override = Some(target_pos);
            out.velocity_override = Some(Vec2::ZERO);
            self.pending_land_squash = 0.24;
            self.clear_travel_target_tracking();
            self.enter_perched_state(target, input.personality);
            out.pose_hint = LifePoseHint::WindowPeek;
            return;
        }

        let spd = walk_speed.min(95.0 * s + dist * 0.9);
        let dir = delta / dist.max(0.001);
        let vel = dir * spd;
        let half_w = CAT_HALF_W * s;
        let min_x = wa.left + half_w;
        let max_x = (wa.right - half_w).max(min_x);
        let min_y = (wa.top + CAT_TOP_MARGIN * s).min(target_pos.y);
        let max_y = (wa.bottom - CAT_BOTTOM_MARGIN * s).max(target_pos.y);

        let next = Vec2::new(
            (input.cat_pos.x + vel.x * dt).clamp(min_x, max_x),
            (input.cat_pos.y + vel.y * dt).clamp(min_y, max_y),
        );
        // [P1-29] 输出真实的步进位移速度（含水平分量），确保调用方驱动四肢迈步不再平移滑行。
        let actual_vel = if dt > 1e-4 {
            (next - input.cat_pos) / dt
        } else {
            vel
        };
        out.position_override = Some(next);
        out.velocity_override = Some(actual_vel);
        let yaw_vec = if actual_vel.length_squared() > 1.0 {
            actual_vel
        } else {
            vel
        };
        out.target_yaw_deg = Some(yaw_vec.x.atan2(yaw_vec.y).to_degrees());
        if yaw_vec.x.abs() > 15.0 {
            self.facing_x = if yaw_vec.x >= 0.0 { 1.0 } else { -1.0 };
        }
    }

    fn step_portal_hop(
        &mut self,
        dt: f32,
        s: f32,
        wa: LifeRect,
        input: &LifeTickInput,
        out: &mut LifeTickOutput,
    ) {
        let (mut phase, mut target, mut target_pos, start_pos, mut timer, mut duration) =
            match self.mode {
                LifeMode::PortalHop {
                    phase,
                    target,
                    target_pos,
                    start_pos,
                    timer,
                    duration,
                    portal_open: _,
                    cat_sink: _,
                } => (phase, target, target_pos, start_pos, timer, duration),
                _ => return,
            };

        // [P1-24 / P1-04] 传送赴窗途中实时跟踪窗口移动；发现目标窗口失效或被关闭则自动安全回退到当前屏猫窝或任务栏。
        if target == RestTarget::WindowLedge {
            if !input.perch_enabled {
                self.mode = LifeMode::Normal;
                self.reset_rest_accumulators(input.personality);
                out.should_detach_anchor = true;
                out.cat_visible = true;
                out.portal_active = false;
                return;
            }
            if !input.window_target_valid {
                let (fb_target, fb_pos) = self.pick_fallback_rest_destination(wa, s, input);
                target = fb_target;
                target_pos = fb_pos;
                self.record_travel_target(target, None, wa);
            } else if let Some(live_rect) = input.target_window_rect.filter(|r| r.is_valid()) {
                target_pos = self.resolve_live_window_target_pos(live_rect, s);
            }
        }

        timer += dt;
        out.owns_cat = true;
        out.force_click_through = true;
        out.should_detach_anchor = true;
        out.velocity_override = Some(Vec2::ZERO);

        let portal_open: f32;
        let cat_sink: f32;

        match phase {
            PortalHopPhase::DiveIn => {
                let u = (timer / duration.max(0.01)).clamp(0.0, 1.0);
                let open = if u < 0.22 {
                    ease_out_back(u / 0.22).max(0.0)
                } else if u <= 0.80 {
                    1.0
                } else {
                    ((1.0 - u) / 0.20).clamp(0.0, 1.0)
                };
                let sink_p = if u <= 0.22 {
                    0.0
                } else {
                    ((u - 0.22) / 0.58).clamp(0.0, 1.0)
                };
                let sink = sink_p * sink_p * PORTAL_MAX_SINK * s;
                out.portal_active = true;
                out.portal_pos = Some(start_pos);
                out.portal_open = open;
                out.cat_sink = sink;
                out.cat_visible = u < 0.80;
                out.position_override = Some(start_pos);
                out.pose_hint = LifePoseHint::PounceCrouch;

                if timer >= duration {
                    phase = PortalHopPhase::VanishPause;
                    timer = 0.0;
                    duration = PORTAL_VANISH_DUR_SECS;
                    portal_open = 0.0;
                    cat_sink = PORTAL_MAX_SINK * s;
                } else {
                    portal_open = open;
                    cat_sink = sink;
                }
            }
            PortalHopPhase::VanishPause => {
                portal_open = 0.0;
                cat_sink = PORTAL_MAX_SINK * s;
                out.portal_active = false;
                out.portal_open = portal_open;
                out.cat_sink = cat_sink;
                out.cat_visible = false;
                out.position_override = Some(target_pos);
                if timer >= duration {
                    phase = PortalHopPhase::PopOut;
                    timer = 0.0;
                    duration = PORTAL_POP_DUR_SECS;
                }
            }
            PortalHopPhase::PopOut => {
                let u = (timer / duration.max(0.01)).clamp(0.0, 1.0);
                portal_open = if u < 0.20 {
                    ease_out_back(u / 0.20).max(0.0)
                } else if u <= 0.78 {
                    1.0
                } else {
                    ((1.0 - u) / 0.22).clamp(0.0, 1.0)
                };
                let rise_p = if u <= 0.20 {
                    0.0
                } else {
                    ((u - 0.20) / 0.58).clamp(0.0, 1.0)
                };
                let ease_out = 1.0 - (1.0 - rise_p) * (1.0 - rise_p);
                cat_sink = (1.0 - ease_out) * PORTAL_MAX_SINK * s;

                out.portal_active = true;
                out.portal_pos = Some(target_pos);
                out.portal_open = portal_open;
                out.cat_sink = cat_sink;
                out.cat_visible = u >= 0.20;
                out.position_override = Some(target_pos);
                out.pose_hint = if u < 0.72 {
                    LifePoseHint::PounceLeap
                } else {
                    LifePoseHint::WakeUp
                };

                if timer >= duration {
                    out.portal_active = false;
                    out.portal_open = 0.0;
                    out.cat_sink = 0.0;
                    out.cat_visible = true;
                    out.land_squash = 0.45;
                    out.should_detach_anchor = false;
                    self.clear_travel_target_tracking();
                    self.enter_perched_state(target, input.personality);
                    return;
                }
            }
        }

        self.mode = LifeMode::PortalHop {
            phase,
            target,
            target_pos,
            start_pos,
            timer,
            duration,
            portal_open,
            cat_sink,
        };
    }

    // ---------------------------------------------------------------------
    // 驱赶 / 专注待机角落模式（跑到任务栏底角趴下待机，摸头/点击/召回立刻回来）
    // ---------------------------------------------------------------------

    fn step_corner_shoo(
        &mut self,
        dt: f32,
        s: f32,
        wa: LifeRect,
        input: &LifeTickInput,
        out: &mut LifeTickOutput,
    ) {
        let (corner_pos, mut remaining) = match self.mode {
            LifeMode::CornerShoo {
                corner_pos,
                remaining,
            } => (corner_pos, remaining),
            _ => return,
        };

        // 摸头或主动点击小猫立刻原谅并回来陪伴！
        if (input.petting_head && input.cursor_move_delta > 0.5) || input.user_clicked_cat {
            self.mode = LifeMode::Normal;
            self.reset_rest_accumulators(input.personality);
            out.owns_cat = false;
            out.pose_hint = LifePoseHint::WakeUp;
            self.pending_land_squash = 0.22;
            self.pending_sound = LifeSoundCue::Purr;
            return;
        }

        let half_w = CAT_HALF_W * s;
        let min_x = wa.left + half_w;
        let max_x = (wa.right - half_w).max(min_x);
        let min_y = wa.top + CAT_TOP_MARGIN * s;
        let max_y = (wa.bottom - TASKBAR_REST_OFFSET * s).max(min_y);

        let sec_offset_x = if input.is_secondary_cat {
            let mid_x = 0.5 * (wa.left + wa.right);
            if corner_pos.x >= mid_x {
                -58.0 * s
            } else {
                58.0 * s
            }
        } else {
            0.0
        };
        let target_pos = Vec2::new(
            (corner_pos.x + sec_offset_x).clamp(min_x, max_x),
            corner_pos.y.clamp(min_y, max_y),
        );

        let delta = target_pos - input.cat_pos;
        let dist = delta.length();
        out.owns_cat = true;

        if dist > 10.0 * s {
            let spd = (250.0 * s).min(120.0 * s + dist * 1.15);
            let dir = delta / dist.max(0.001);
            let vel = dir * spd;
            let next = Vec2::new(
                (input.cat_pos.x + vel.x * dt).clamp(min_x, max_x),
                (input.cat_pos.y + vel.y * dt).clamp(min_y, max_y),
            );
            let actual_vel = if dt > 1e-4 {
                (next - input.cat_pos) / dt
            } else {
                vel
            };
            out.position_override = Some(next);
            out.velocity_override = Some(actual_vel);
            let yaw_vec = if actual_vel.length_squared() > 1.0 {
                actual_vel
            } else {
                vel
            };
            out.target_yaw_deg = Some(yaw_vec.x.atan2(yaw_vec.y).to_degrees());
            if yaw_vec.x.abs() > 15.0 {
                self.facing_x = if yaw_vec.x >= 0.0 { 1.0 } else { -1.0 };
            }
            out.pose_hint = if yaw_vec.length() > 195.0 * s {
                LifePoseHint::Run
            } else {
                LifePoseHint::Walk
            };
        } else {
            out.position_override = Some(target_pos);
            out.velocity_override = Some(Vec2::ZERO);
            out.pose_hint = LifePoseHint::LieDown;
            if remaining.is_finite() {
                remaining -= dt;
                if remaining <= 0.0 {
                    self.mode = LifeMode::Normal;
                    self.reset_rest_accumulators(input.personality);
                    out.owns_cat = false;
                    out.pose_hint = LifePoseHint::WakeUp;
                    return;
                }
            }
        }

        self.mode = LifeMode::CornerShoo {
            corner_pos,
            remaining,
        };
    }

    // ---------------------------------------------------------------------
    // 侧边躲猫猫（空间猫洞进出 + 100% 穿透）
    // ---------------------------------------------------------------------

    fn start_edge_peekaboo(
        &mut self,
        start_pos: Vec2,
        wa: LifeRect,
        s: f32,
        bed: &CatBedInput,
    ) {
        let side = if self.next_unit_f32() < 0.5 {
            PeekSide::Left
        } else {
            PeekSide::Right
        };
        let peek_y = wa.top + wa.height() * self.roll_range(0.30, 0.68);
        let duration = self.roll_range(3.5, 6.0);
        let bed_geom = if bed.enabled {
            Some((bed.center.x, bed.width))
        } else {
            None
        };
        let return_pos = compute_peek_return_spot(wa, s, bed_geom, self.next_unit_f32());
        self.mode = LifeMode::EdgePeekaboo {
            side,
            phase: PeekabooPhase::DiveIn,
            timer: 0.0,
            duration,
            peek_y,
            start_pos,
            return_pos,
            needs_retract: false,
            retract_from_x: start_pos.x,
            portal_pop_started: false,
        };
        self.pending_eggs.push(LifeEggTrigger::PortalHop);
        self.pending_sound = LifeSoundCue::PortalWhoosh;
    }

    fn step_edge_peekaboo(
        &mut self,
        dt: f32,
        s: f32,
        wa: LifeRect,
        input: &LifeTickInput,
        out: &mut LifeTickOutput,
    ) {
        let (
            side,
            mut phase,
            mut timer,
            duration,
            mut peek_y,
            mut start_pos,
            mut return_pos,
            mut needs_retract,
            mut retract_from_x,
            mut portal_pop_started,
        ) = match self.mode {
            LifeMode::EdgePeekaboo {
                side,
                phase,
                timer,
                duration,
                peek_y,
                start_pos,
                return_pos,
                needs_retract,
                retract_from_x,
                portal_pop_started,
            } => (
                side,
                phase,
                timer,
                duration,
                peek_y,
                start_pos,
                return_pos,
                needs_retract,
                retract_from_x,
                portal_pop_started,
            ),
            _ => return,
        };

        let left_side = side == PeekSide::Left;
        let hidden_x = if left_side {
            wa.left - 54.0 * s
        } else {
            wa.right + 54.0 * s
        };
        let peek_out_x = if left_side {
            wa.left + 6.0 * s
        } else {
            wa.right - 6.0 * s
        };
        let shy_peek_x = if left_side {
            wa.left - 14.0 * s
        } else {
            wa.right + 14.0 * s
        };
        // [实机 P1-A] 左屏 +82°、右屏 -82°，与 cat-core 的 `-body_rot_deg.to_radians()` 严格同号：
        // 左屏顺时针偏转向右探入屏幕、右屏逆时针偏转向左探入屏幕。
        let target_rot = if left_side { 82.0 } else { -82.0 };

        timer += dt;
        out.owns_cat = true;
        out.force_click_through = true;
        out.pose_hint = LifePoseHint::Sit;
        out.velocity_override = Some(Vec2::ZERO);

        match phase {
            PeekabooPhase::DiveIn => {
                out.should_detach_anchor = true;
                out.position_override = Some(start_pos);
                if timer >= PEEK_PORTAL_DUR_SECS {
                    out.portal_active = false;
                    out.portal_open = 0.0;
                    out.cat_sink = PORTAL_MAX_SINK * s;
                    out.cat_visible = false;
                } else {
                    let u = (timer / PEEK_PORTAL_DUR_SECS).clamp(0.0, 1.0);
                    let portal_open = if u < 0.22 {
                        ease_out_back(u / 0.22).max(0.0)
                    } else if u <= 0.80 {
                        1.0
                    } else {
                        ((1.0 - u) / 0.20).clamp(0.0, 1.0)
                    };
                    let sink_p = if u <= 0.22 {
                        0.0
                    } else {
                        ((u - 0.22) / 0.58).clamp(0.0, 1.0)
                    };
                    out.portal_active = true;
                    out.portal_pos = Some(start_pos);
                    out.portal_open = portal_open;
                    out.cat_sink = sink_p * sink_p * PORTAL_MAX_SINK * s;
                    out.cat_visible = u < 0.80;
                }

                if timer >= PEEK_PORTAL_DUR_SECS + PEEK_VANISH_PAUSE_SECS {
                    phase = PeekabooPhase::Peeking;
                    timer = 0.0;
                    out.position_override = Some(Vec2::new(hidden_x, peek_y));
                    out.cat_visible = false;
                }
            }
            PeekabooPhase::Peeking => {
                let in_u = (timer / 0.32).clamp(0.0, 1.0);
                let e = 1.0 - (1.0 - in_u) * (1.0 - in_u);
                let px = hidden_x + (peek_out_x - hidden_x) * e;
                let peek_pos = Vec2::new(px, peek_y);
                out.position_override = Some(peek_pos);
                out.body_rot_deg = target_rot * (0.65 + 0.35 * e);
                out.target_yaw_deg = Some(if left_side { 20.0 } else { -20.0 });

                if timer > 0.28 && input.cursor_pos.distance(peek_pos) <= PEEK_CAUGHT_DIST * s {
                    self.pending_eggs.push(LifeEggTrigger::EdgePeekaboo);
                    start_pos = peek_pos;
                    phase = PeekabooPhase::CaughtHide;
                    timer = 0.0;
                } else if timer >= duration {
                    phase = PeekabooPhase::RetractAndPortalOut;
                    timer = 0.0;
                    needs_retract = true;
                    retract_from_x = px;
                    portal_pop_started = false;
                }
            }
            PeekabooPhase::CaughtHide => {
                let px = if timer < 0.22 {
                    let u = (timer / 0.22).clamp(0.0, 1.0);
                    start_pos.x + (hidden_x - start_pos.x) * u
                } else {
                    hidden_x
                };
                out.position_override = Some(Vec2::new(px, peek_y));
                out.body_rot_deg = target_rot;
                if timer >= 0.92 {
                    let shift = if self.next_unit_f32() < 0.5 {
                        -55.0 * s
                    } else {
                        55.0 * s
                    };
                    let min_y = wa.top + wa.height() * 0.30;
                    let max_y = wa.top + wa.height() * 0.68;
                    peek_y = (peek_y + shift).clamp(min_y, max_y);
                    phase = PeekabooPhase::ShySecondPeek;
                    timer = 0.0;
                }
            }
            PeekabooPhase::ShySecondPeek => {
                let out_u = if timer < 0.20 {
                    timer / 0.20
                } else if timer > 0.82 {
                    (1.0 - (timer - 0.82) / 0.18).max(0.0)
                } else {
                    1.0
                };
                let px = hidden_x + (shy_peek_x - hidden_x) * out_u;
                out.position_override = Some(Vec2::new(px, peek_y));
                out.body_rot_deg = target_rot;
                if timer >= 1.0 {
                    phase = PeekabooPhase::RetractAndPortalOut;
                    timer = 0.0;
                    needs_retract = false;
                    portal_pop_started = false;
                }
            }
            PeekabooPhase::RetractAndPortalOut => {
                if needs_retract {
                    let ru = (timer / PEEK_RETRACT_DUR_SECS).clamp(0.0, 1.0);
                    let px = retract_from_x + (hidden_x - retract_from_x) * ru;
                    out.position_override = Some(Vec2::new(px, peek_y));
                    out.body_rot_deg = target_rot;
                    if timer >= PEEK_RETRACT_DUR_SECS {
                        needs_retract = false;
                        timer = 0.0;
                    }
                } else {
                    if !portal_pop_started {
                        portal_pop_started = true;
                        let bed_geom = if input.cat_bed.enabled {
                            Some((input.cat_bed.center.x, input.cat_bed.width))
                        } else {
                            None
                        };
                        return_pos =
                            compute_peek_return_spot(wa, s, bed_geom, self.next_unit_f32());
                        self.pending_sound = LifeSoundCue::PortalWhoosh;
                    }

                    let u = (timer / PEEK_PORTAL_DUR_SECS).clamp(0.0, 1.0);
                    let portal_open = if u < 0.20 {
                        ease_out_back(u / 0.20).max(0.0)
                    } else if u <= 0.78 {
                        1.0
                    } else {
                        ((1.0 - u) / 0.22).clamp(0.0, 1.0)
                    };
                    let rise_p = if u <= 0.20 {
                        0.0
                    } else {
                        ((u - 0.20) / 0.58).clamp(0.0, 1.0)
                    };
                    let ease_out = 1.0 - (1.0 - rise_p) * (1.0 - rise_p);
                    out.position_override = Some(return_pos);
                    out.portal_active = true;
                    out.portal_pos = Some(return_pos);
                    out.portal_open = portal_open;
                    out.cat_sink = (1.0 - ease_out) * PORTAL_MAX_SINK * s;
                    out.cat_visible = u >= 0.20;
                    out.body_rot_deg = 0.0;

                    if timer >= PEEK_PORTAL_DUR_SECS {
                        out.portal_active = false;
                        out.portal_open = 0.0;
                        out.cat_sink = 0.0;
                        out.cat_visible = true;
                        out.land_squash = 0.24;
                        self.mode = LifeMode::Normal;
                        self.reset_rest_accumulators(input.personality);
                        return;
                    }
                }
            }
        }

        self.mode = LifeMode::EdgePeekaboo {
            side,
            phase,
            timer,
            duration,
            peek_y,
            start_pos,
            return_pos,
            needs_retract,
            retract_from_x,
            portal_pop_started,
        };
    }

    // ---------------------------------------------------------------------
    // 窗沿 / 任务栏 / 3D 猫窝休息状态
    // ---------------------------------------------------------------------

    fn enter_perched_state(&mut self, target: RestTarget, personality: LifePersonalityWeights) {
        self.awake_session_secs = 0.0;
        self.mode = match target {
            RestTarget::WindowLedge => LifeMode::PerchedWindow {
                rest_elapsed: 0.0,
                rest_budget: self.roll_perch_rest_budget(personality),
                nap_budget: self.roll_perch_nap_budget(personality),
                sleeping: false,
                anchored_hop_y: 0.0,
                anchored_hop_vy: 0.0,
            },
            RestTarget::Taskbar => LifeMode::PerchedTaskbar {
                rest_elapsed: 0.0,
                rest_budget: self.roll_perch_rest_budget(personality),
                nap_budget: self.roll_perch_nap_budget(personality),
                sleeping: false,
            },
            RestTarget::CatBed { slot } => {
                self.pending_eggs.push(LifeEggTrigger::CatBoxPlay);
                LifeMode::InCatBed {
                    slot,
                    quiet_pinned: false,
                    inside_secs: 0.0,
                    happy_timer: 0.0,
                }
            }
        };
    }

    fn step_perched_window(
        &mut self,
        dt: f32,
        s: f32,
        wa: LifeRect,
        input: &LifeTickInput,
        out: &mut LifeTickOutput,
    ) {
        let (mut rest_elapsed, rest_budget, nap_budget, mut sleeping, mut hop_y, mut hop_vy) =
            match self.mode {
                LifeMode::PerchedWindow {
                    rest_elapsed,
                    rest_budget,
                    nap_budget,
                    sleeping,
                    anchored_hop_y,
                    anchored_hop_vy,
                } => (
                    rest_elapsed,
                    rest_budget,
                    nap_budget,
                    sleeping,
                    anchored_hop_y,
                    anchored_hop_vy,
                ),
                _ => return,
            };

        if !input.perch_enabled || input.user_clicked_cat {
            self.mode = LifeMode::Normal;
            self.reset_rest_accumulators(input.personality);
            out.should_detach_anchor = true;
            out.pose_hint = LifePoseHint::WakeUp;
            return;
        }

        if !input.petting_head {
            rest_elapsed += dt;
        }
        if rest_elapsed >= nap_budget {
            sleeping = true;
        }

        // 窗沿上冲弹跳重力积分（窗口追上来不会穿模）。
        if hop_y < 0.0 || hop_vy < 0.0 {
            hop_y -= input.window.window_delta.y;
            if hop_y >= 0.0 {
                hop_y = 0.0;
                if hop_vy > 0.0 && input.window.window_delta.y < -0.5 {
                    hop_vy = 0.0;
                }
            }
            hop_vy += GRAVITY_FALL * s * dt;
            hop_y += hop_vy * dt;
            let min_hop = (wa.top + CAT_TOP_MARGIN * s) - input.cat_pos.y;
            if hop_y < min_hop {
                hop_y = min_hop;
                if hop_vy < 0.0 {
                    hop_vy = 0.0;
                }
            }
            if hop_y >= 0.0 {
                hop_y = 0.0;
                hop_vy = 0.0;
                self.squeeze_visual = self.squeeze_visual.max(0.16);
            }
        }

        out.owns_cat = true;
        out.velocity_override = Some(Vec2::ZERO);
        if hop_y.abs() > 0.05 {
            out.position_override = Some(Vec2::new(input.cat_pos.x, input.cat_pos.y + hop_y));
        }
        out.pose_hint = if sleeping {
            LifePoseHint::Sleep
        } else {
            LifePoseHint::WindowPeek
        };

        // 自主休息够了且人类仍在活跃操作且不在打字时，伸个懒腰回来陪你。
        if rest_elapsed >= rest_budget
            && effective_key_age(input) >= TYPING_ACTIVE_WINDOW_SECS
            && self.global_idle_secs < 45.0
        {
            self.mode = LifeMode::Normal;
            self.reset_rest_accumulators(input.personality);
            out.should_detach_anchor = true;
            out.pose_hint = LifePoseHint::WakeUp;
            return;
        }

        self.mode = LifeMode::PerchedWindow {
            rest_elapsed,
            rest_budget,
            nap_budget,
            sleeping,
            anchored_hop_y: hop_y,
            anchored_hop_vy: hop_vy,
        };
    }

    fn step_perched_taskbar(
        &mut self,
        dt: f32,
        _s: f32,
        _wa: LifeRect,
        input: &LifeTickInput,
        out: &mut LifeTickOutput,
    ) {
        let (mut rest_elapsed, rest_budget, nap_budget, mut sleeping) = match self.mode {
            LifeMode::PerchedTaskbar {
                rest_elapsed,
                rest_budget,
                nap_budget,
                sleeping,
            } => (rest_elapsed, rest_budget, nap_budget, sleeping),
            _ => return,
        };

        if input.user_clicked_cat {
            self.mode = LifeMode::Normal;
            self.reset_rest_accumulators(input.personality);
            out.pose_hint = LifePoseHint::WakeUp;
            return;
        }

        if !input.petting_head {
            rest_elapsed += dt;
        }
        if rest_elapsed >= nap_budget {
            sleeping = true;
        }

        out.owns_cat = true;
        out.velocity_override = Some(Vec2::ZERO);
        out.pose_hint = if sleeping {
            LifePoseHint::Sleep
        } else {
            LifePoseHint::WindowPeek
        };

        if rest_elapsed >= rest_budget
            && effective_key_age(input) >= TYPING_ACTIVE_WINDOW_SECS
            && self.global_idle_secs < 45.0
        {
            self.mode = LifeMode::Normal;
            self.reset_rest_accumulators(input.personality);
            out.pose_hint = LifePoseHint::WakeUp;
            return;
        }

        self.mode = LifeMode::PerchedTaskbar {
            rest_elapsed,
            rest_budget,
            nap_budget,
            sleeping,
        };
    }

    fn step_in_cat_bed(
        &mut self,
        dt: f32,
        s: f32,
        _wa: LifeRect,
        input: &LifeTickInput,
        out: &mut LifeTickOutput,
    ) {
        let (slot, quiet_pinned, mut inside_secs, mut happy_timer) = match self.mode {
            LifeMode::InCatBed {
                slot,
                quiet_pinned,
                inside_secs,
                happy_timer,
            } => (slot, quiet_pinned, inside_secs, happy_timer),
            _ => return,
        };

        if !input.cat_bed.enabled {
            self.mode = LifeMode::Normal;
            self.reset_rest_accumulators(input.personality);
            self.box_cooldown = self.roll_box_cooldown(input.personality);
            return;
        }

        if happy_timer > 0.0 {
            happy_timer = (happy_timer - dt).max(0.0);
        }
        if input.cat_bed.bed_poked {
            happy_timer = 0.85;
            inside_secs = 0.0;
            self.pending_sound = LifeSoundCue::Purr;
            self.pending_eggs.push(LifeEggTrigger::CatBoxPlay);
        }

        inside_secs += dt;

        // 安静收纳铁律：quiet_pinned == true 绝对不因移鼠、晃鼠或超时出窝！
        if !quiet_pinned {
            let dist_m = input.cursor_pos.distance(input.cat_pos);
            let startled_out = inside_secs > 3.0
                && input.cursor_move_delta > 16.0
                && input.cursor_speed > 680.0
                && dist_m < 85.0 * s;
            let timeout_out = inside_secs > 42.0
                && input.personality.personality != LifePersonality::Lazy;
            if startled_out || timeout_out {
                self.mode = LifeMode::Normal;
                self.reset_rest_accumulators(input.personality);
                self.box_cooldown = self.roll_box_cooldown(input.personality);
                out.land_squash = 0.25;
                return;
            }
        }

        let seat_pos = input
            .cat_bed
            .slot_positions
            .get(slot)
            .and_then(|v| *v)
            .unwrap_or(input.cat_bed.center);

        // 入窝 18s 前揣手趴 (WindowPeek)，18s..19.6s 平滑过渡 LieDown，>=19.6s 进入 Sleep。
        let pose_hint = if happy_timer > 0.0 || inside_secs < BED_LOAF_TO_SLEEP_SECS {
            LifePoseHint::WindowPeek
        } else if inside_secs < BED_LOAF_TO_SLEEP_SECS + BED_LIE_TO_SLEEP_SECS {
            LifePoseHint::LieDown
        } else {
            LifePoseHint::Sleep
        };

        out.owns_cat = true;
        out.position_override = Some(seat_pos);
        out.velocity_override = Some(Vec2::ZERO);
        out.pose_hint = pose_hint;
        out.force_click_through = false;

        self.mode = LifeMode::InCatBed {
            slot,
            quiet_pinned,
            inside_secs,
            happy_timer,
        };
    }

    // ---------------------------------------------------------------------
    // 3 分钟离座回归迎接（严格跳过 quiet_pinned 窝内猫）
    // ---------------------------------------------------------------------

    fn update_welcome_coordinator(&mut self, dt: f32, input: &LifeTickInput) {
        let ext_idle = if input.global_input_idle_secs.is_finite()
            && input.global_input_idle_secs > 0.0
        {
            Some(input.global_input_idle_secs)
        } else {
            None
        };
        let ext_dropped = ext_idle.is_some_and(|e| e + 1.0 < self.global_idle_secs);
        let active = input.cursor_move_delta > 3.0 || input.any_input_event || ext_dropped;
        if active {
            if self.away_pending_welcome
                && self.welcome_cooldown <= 0.0
                && !matches!(
                    self.mode,
                    LifeMode::PaperCrush { .. }
                        | LifeMode::FlingBite { .. }
                        | LifeMode::CornerShoo { .. }
                )
            {
                self.away_pending_welcome = false;
                self.welcome_cooldown = WELCOME_COOLDOWN_SECS;
                // 安静收纳铁律：quiet_pinned 窝内猫绝对不被 3 分钟欢迎踢出！
                if !self.is_quiet_pinned() {
                    if matches!(
                        self.mode,
                        LifeMode::PerchedWindow { .. } | LifeMode::LiquidSqueeze { .. }
                    ) {
                        self.pending_detach_anchor = true;
                    }
                    self.clear_travel_target_tracking();
                    self.mode = LifeMode::WelcomeBack {
                        phase: WelcomePhase::StretchWake,
                        timer: 0.0,
                        target_pos: input.cursor_pos,
                    };
                }
            }
            self.global_idle_secs = ext_idle.filter(|_| ext_dropped).unwrap_or(0.0);
        } else {
            self.global_idle_secs += dt;
            if let Some(e) = ext_idle {
                self.global_idle_secs = self.global_idle_secs.max(e);
            }
            if self.global_idle_secs >= WELCOME_AWAY_THRESHOLD_SECS && self.welcome_cooldown <= 0.0
            {
                self.away_pending_welcome = true;
            }
        }
    }

    fn step_welcome_back(
        &mut self,
        dt: f32,
        s: f32,
        wa: LifeRect,
        input: &LifeTickInput,
        out: &mut LifeTickOutput,
    ) {
        let (mut phase, mut timer, mut target_pos) = match self.mode {
            LifeMode::WelcomeBack {
                phase,
                timer,
                target_pos,
            } => (phase, timer, target_pos),
            _ => return,
        };

        timer += dt;
        out.owns_cat = true;

        match phase {
            WelcomePhase::StretchWake => {
                out.velocity_override = Some(Vec2::ZERO);
                out.pose_hint = LifePoseHint::Stretch;
                if timer >= 1.05 {
                    phase = WelcomePhase::TrotToCursor;
                    timer = 0.0;
                    target_pos = input.cursor_pos;
                }
            }
            WelcomePhase::TrotToCursor => {
                let delta = input.cursor_pos - input.cat_pos;
                let dist = delta.length();
                let stop_dist = 115.0 * s;
                if dist <= stop_dist || timer >= 1.8 {
                    phase = WelcomePhase::SlowBlinkHeart;
                    timer = 0.0;
                    out.velocity_override = Some(Vec2::ZERO);
                    out.pose_hint = LifePoseHint::SlowBlinkHeart;
                    out.slow_blink_heart = true;
                } else {
                    let spd = ((dist - stop_dist) * 3.0 + 75.0 * s).min(210.0 * s);
                    let step = (dist - stop_dist).min(spd * dt);
                    let dir = delta / dist.max(0.001);
                    let half_w = CAT_HALF_W * s;
                    let next = Vec2::new(
                        (input.cat_pos.x + dir.x * step)
                            .clamp(wa.left + half_w, (wa.right - half_w).max(wa.left + half_w)),
                        (input.cat_pos.y + dir.y * step).clamp(
                            wa.top + CAT_TOP_MARGIN * s,
                            (wa.bottom - CAT_BOTTOM_MARGIN * s).max(wa.top + CAT_TOP_MARGIN * s),
                        ),
                    );
                    out.position_override = Some(next);
                    out.velocity_override = Some(dir * spd);
                    out.target_yaw_deg = Some(if delta.x >= 0.0 { 42.0 } else { -42.0 });
                    out.pose_hint = LifePoseHint::Walk;
                }
            }
            WelcomePhase::SlowBlinkHeart => {
                out.velocity_override = Some(Vec2::ZERO);
                out.pose_hint = LifePoseHint::SlowBlinkHeart;
                out.slow_blink_heart = true;
                out.target_yaw_deg =
                    Some(((input.cursor_pos.x - input.cat_pos.x) * 0.08).clamp(-24.0, 24.0));
                if timer >= 1.35 {
                    self.mode = LifeMode::Normal;
                    self.reset_rest_accumulators(input.personality);
                    return;
                }
            }
        }

        self.mode = LifeMode::WelcomeBack {
            phase,
            timer,
            target_pos,
        };
    }

    // ---------------------------------------------------------------------
    // 目标选择与性格加权随机工具
    // ---------------------------------------------------------------------

    fn pick_rest_destination(
        &mut self,
        wa: LifeRect,
        s: f32,
        input: &LifeTickInput,
        prefer_bed: bool,
    ) -> (RestTarget, Vec2) {
        if prefer_bed && input.cat_bed.enabled {
            if let Some((slot, seat)) = self.find_free_bed_slot(&input.cat_bed) {
                return (RestTarget::CatBed { slot }, seat);
            }
        }
        if input.window_target_valid {
            if let Some(win_pos) = input.suggested_window_perch {
                if win_pos.is_finite() {
                    return (RestTarget::WindowLedge, win_pos);
                }
            }
        }
        let tb = self.pick_organic_taskbar_spot(wa, s, input.cat_pos, input.cursor_pos);
        (RestTarget::Taskbar, tb)
    }

    /// 赴窗目标窗口失效/不可达时的安全回退目标：优先当前屏空闲猫窝，否则回退当前屏任务栏。
    fn pick_fallback_rest_destination(
        &mut self,
        wa: LifeRect,
        s: f32,
        input: &LifeTickInput,
    ) -> (RestTarget, Vec2) {
        if input.cat_bed.enabled {
            if let Some((slot, seat)) = self.find_free_bed_slot(&input.cat_bed) {
                return (RestTarget::CatBed { slot }, seat);
            }
        }
        let tb = self.pick_organic_taskbar_spot(wa, s, input.cat_pos, input.cursor_pos);
        (RestTarget::Taskbar, tb)
    }

    fn record_travel_target(
        &mut self,
        target: RestTarget,
        hwnd: Option<isize>,
        wa: LifeRect,
    ) {
        if target == RestTarget::WindowLedge {
            self.travel_target_hwnd = hwnd;
            self.travel_work_area = Some(wa);
        } else {
            self.travel_target_hwnd = None;
            self.travel_work_area = Some(wa);
        }
    }

    fn record_travel_window_offset(
        &mut self,
        target: RestTarget,
        target_pos: Vec2,
        rect: Option<LifeRect>,
    ) {
        if target != RestTarget::WindowLedge {
            self.travel_window_offset_ratio = 0.5;
            self.travel_window_y_offset = None;
            return;
        }
        if let Some(r) = rect.filter(|r| r.is_valid()) {
            let ratio = ((target_pos.x - r.left) / r.width().max(1.0)).clamp(0.15, 0.85);
            self.travel_window_offset_ratio = ratio;
            self.travel_window_y_offset = Some(target_pos.y - r.top);
        } else {
            self.travel_window_offset_ratio = 0.5;
            self.travel_window_y_offset = None;
        }
    }

    fn resolve_live_window_target_pos(&self, rect: LifeRect, s: f32) -> Vec2 {
        let w = rect.width().max(1.0);
        let pad = (CAT_HALF_W * s).min(w * 0.25);
        let min_x = rect.left + pad;
        let max_x = (rect.right - pad).max(min_x);
        let target_x = (rect.left + self.travel_window_offset_ratio.clamp(0.0, 1.0) * w)
            .clamp(min_x, max_x);
        let y_off = self.travel_window_y_offset.unwrap_or(-WINDOW_LEDGE_OFFSET * s);
        Vec2::new(target_x, rect.top + y_off)
    }

    fn clear_travel_target_tracking(&mut self) {
        self.travel_target_hwnd = None;
        self.travel_work_area = None;
        self.travel_window_offset_ratio = 0.5;
        self.travel_window_y_offset = None;
    }

    fn reset_rest_accumulators(&mut self, personality: LifePersonalityWeights) {
        self.awake_session_secs = 0.0;
        self.sustained_typing_secs = 0.0;
        self.wake_grace_secs = 8.0;
        self.reroll_budgets(personality);
        self.clear_travel_target_tracking();
    }

    /// 计算带 `80..220 * scale` 有机斜向偏移的任务栏落点，杜绝 90° 垂直电梯式下冲。
    fn pick_organic_taskbar_spot(
        &mut self,
        wa: LifeRect,
        s: f32,
        cat_pos: Vec2,
        cursor_pos: Vec2,
    ) -> Vec2 {
        let half_w = CAT_HALF_W * s;
        let min_x = wa.left + half_w + 40.0 * s;
        let max_x = (wa.right - half_w - 40.0 * s).max(min_x);
        let y = (wa.bottom - TASKBAR_REST_OFFSET * s).max(wa.top + WINDOW_LEDGE_OFFSET * s);
        if max_x <= min_x + 10.0 {
            return Vec2::new(cat_pos.x.clamp(min_x, max_x), y);
        }

        let mag = self.roll_range(80.0, 220.0) * s;
        let space_left = cat_pos.x - min_x;
        let space_right = max_x - cat_pos.x;
        let prefer_dir = if space_right < mag * 0.65 && space_left >= space_right {
            -1.0
        } else if space_left < mag * 0.65 && space_right >= space_left {
            1.0
        } else if (cursor_pos.x - cat_pos.x).abs() > 35.0 * s {
            let away = if cat_pos.x >= cursor_pos.x { 1.0 } else { -1.0 };
            if self.next_unit_f32() < 0.72 {
                away
            } else {
                -away
            }
        } else if self.next_unit_f32() < 0.5 {
            1.0
        } else {
            -1.0
        };

        Vec2::new((cat_pos.x + prefer_dir * mag).clamp(min_x, max_x), y)
    }

    fn find_free_bed_slot(&self, bed: &CatBedInput) -> Option<(usize, Vec2)> {
        if !bed.enabled {
            return None;
        }
        for (i, pos_opt) in bed.slot_positions.iter().enumerate() {
            if let Some(pos) = *pos_opt {
                if !bed.slot_occupied[i] {
                    return Some((i, pos));
                }
            }
        }
        None
    }

    fn reset_transient_physics(&mut self) {
        self.squeeze_target = 0.0;
        self.squeeze_visual = 0.0;
        self.squeeze_vel = 0.0;
        self.liquid_egg_emitted = false;
        self.fling_vel = Vec2::ZERO;
        self.prev_anchor_up_speed = 0.0;
        self.popup_egg_emitted = false;
    }

    fn flush_pending(&mut self, out: &mut LifeTickOutput) {
        if !self.pending_eggs.is_empty() {
            out.egg_triggers.append(&mut self.pending_eggs);
        }
        if self.pending_sound != LifeSoundCue::None {
            out.sound_cue = self.pending_sound;
            self.pending_sound = LifeSoundCue::None;
        }
        if self.pending_land_squash > 0.0 {
            out.land_squash = out.land_squash.max(self.pending_land_squash);
            self.pending_land_squash = 0.0;
        }
        if self.pending_detach_anchor {
            out.should_detach_anchor = true;
            self.pending_detach_anchor = false;
        }
    }

    fn reroll_budgets(&mut self, p: LifePersonalityWeights) {
        self.awake_play_budget = self.roll_awake_play_budget(p);
        self.perch_idle_budget = self.roll_perch_idle_budget(p);
    }

    fn roll_perch_rest_budget(&mut self, p: LifePersonalityWeights) -> f32 {
        match p.personality {
            LifePersonality::Aloof => self.roll_range(55.0, 110.0),
            LifePersonality::Lazy => self.roll_range(65.0, 130.0),
            LifePersonality::Clingy => self.roll_range(14.0, 28.0),
            LifePersonality::Chaotic => self.roll_range(28.0, 62.0),
            LifePersonality::Curious => self.roll_range(48.0, 96.0),
        }
    }

    fn roll_awake_play_budget(&mut self, p: LifePersonalityWeights) -> f32 {
        match p.personality {
            LifePersonality::Aloof => self.roll_range(10.0, 28.0),
            LifePersonality::Lazy => self.roll_range(8.0, 24.0),
            LifePersonality::Clingy => self.roll_range(45.0, 110.0),
            LifePersonality::Chaotic => self.roll_range(22.0, 65.0),
            LifePersonality::Curious => self.roll_range(18.0, 55.0),
        }
    }

    fn roll_perch_idle_budget(&mut self, p: LifePersonalityWeights) -> f32 {
        match p.personality {
            LifePersonality::Aloof => self.roll_range(5.0, 13.0),
            LifePersonality::Lazy => self.roll_range(4.0, 11.0),
            LifePersonality::Clingy => self.roll_range(18.0, 38.0),
            LifePersonality::Chaotic => self.roll_range(12.0, 26.0),
            LifePersonality::Curious => self.roll_range(7.0, 18.0),
        }
    }

    fn roll_perch_nap_budget(&mut self, p: LifePersonalityWeights) -> f32 {
        match p.personality {
            LifePersonality::Lazy => self.roll_range(8.0, 18.0),
            LifePersonality::Chaotic => self.roll_range(18.0, 36.0),
            _ => self.roll_range(12.0, 30.0),
        }
    }

    fn roll_box_cooldown(&mut self, p: LifePersonalityWeights) -> f32 {
        match p.personality {
            LifePersonality::Lazy => self.roll_range(18.0, 34.0),
            LifePersonality::Aloof => self.roll_range(24.0, 42.0),
            LifePersonality::Chaotic => self.roll_range(30.0, 52.0),
            _ => self.roll_range(22.0, 45.0),
        }
    }

    fn roll_peekaboo_cooldown(&mut self, first_time: bool, p: LifePersonalityWeights) -> f32 {
        let base = if first_time {
            self.roll_range(45.0, 85.0)
        } else {
            self.roll_range(90.0, 150.0)
        };
        let play_scale = p.play_drive.clamp(0.4, 2.0);
        base / play_scale
    }

    fn roll_shoo_standby_duration(&mut self, p: LifePersonalityWeights) -> f32 {
        match p.personality {
            LifePersonality::Clingy => self.roll_range(14.0, 22.0),
            LifePersonality::Aloof => self.roll_range(26.0, 40.0),
            LifePersonality::Lazy => self.roll_range(28.0, 44.0),
            _ => self.roll_range(18.0, 32.0),
        }
    }

    fn roll_range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_unit_f32()
    }

    fn next_unit_f32(&mut self) -> f32 {
        // SplitMix64：零外部依赖、均匀分布、可复现。
        self.rng_state = self.rng_state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.rng_state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        ((z >> 40) as f32) / ((1u32 << 24) as f32)
    }
}

// =========================================================================
// 纯函数几何与缓动辅助
// =========================================================================

fn sanitize_scale(scale: f32) -> f32 {
    if scale.is_finite() {
        scale.clamp(0.25, 4.0)
    } else {
        1.0
    }
}

fn effective_key_age(input: &LifeTickInput) -> f32 {
    if input.last_valid_key_age_secs.is_finite() {
        input.last_valid_key_age_secs.max(0.0)
    } else {
        input.time_since_last_key.max(0.0)
    }
}

fn compute_corner_standby_spot(wa: LifeRect, s: f32, prefer_right: bool) -> Vec2 {
    let half_w = CAT_HALF_W * s;
    let min_x = wa.left + half_w + 24.0 * s;
    let max_x = (wa.right - half_w - 24.0 * s).max(min_x);
    let x = if prefer_right {
        (wa.right - 92.0 * s).clamp(min_x, max_x)
    } else {
        (wa.left + 92.0 * s).clamp(min_x, max_x)
    };
    let y = (wa.bottom - TASKBAR_REST_OFFSET * s).max(wa.top + CAT_TOP_MARGIN * s);
    Vec2::new(x, y)
}

fn ease_out_back(t: f32) -> f32 {
    const C1: f32 = 1.70158;
    const C3: f32 = C1 + 1.0;
    let x = t - 1.0;
    1.0 + C3 * x * x * x + C1 * x * x
}

fn compute_peek_return_spot(
    wa: LifeRect,
    s: f32,
    bed_center_and_width: Option<(f32, f32)>,
    rand_u: f32,
) -> Vec2 {
    let margin_x = 76.0 * s;
    let ry = wa.bottom - 44.0 * s;
    let min_x = wa.left + margin_x;
    let max_x = (wa.right - margin_x).max(min_x);

    let rx = if let Some((bx, bed_w)) = bed_center_and_width {
        let half_bed = bed_w * 0.5;
        let gap = 58.0 * s;
        let left_room = bx - half_bed - wa.left;
        let right_room = wa.right - (bx + half_bed);
        let mut cand = if left_room >= right_room && left_room > margin_x + gap * 0.5 {
            bx - half_bed - gap
        } else {
            bx + half_bed + gap
        };
        cand = cand.clamp(min_x, max_x);
        if (cand - bx).abs() < half_bed + 36.0 * s {
            cand = if left_room >= right_room {
                min_x
            } else {
                max_x
            };
        }
        cand
    } else {
        (wa.left + wa.width() * (0.24 + rand_u * 0.52))
            .clamp(wa.left + 88.0 * s, (wa.right - 88.0 * s).max(wa.left + 88.0 * s))
    };

    Vec2::new(rx, ry)
}

#[allow(clippy::too_many_arguments)]
fn compute_fling_retreat_target(
    cat_pos: Vec2,
    cursor_vis: Vec2,
    facing_x: f32,
    min_safe_dist: f32,
    s: f32,
    min_x: f32,
    max_x: f32,
    min_y: f32,
    floor_y: f32,
) -> Vec2 {
    let raw = Vec2::new(cat_pos.x - cursor_vis.x, (cat_pos.y - 2.0 * s) - cursor_vis.y);
    let r_dist = raw.length();
    let dir = if r_dist < 1.0 {
        Vec2::new(-facing_x, 0.0)
    } else {
        raw / r_dist
    };

    let goal_dist = min_safe_dist + 48.0 * s;
    let mut cand = Vec2::new(
        (cursor_vis.x + dir.x * goal_dist).clamp(min_x, max_x),
        (cursor_vis.y + dir.y * goal_dist).clamp(min_y, floor_y),
    );
    if cand.distance(cursor_vis) < min_safe_dist + 40.0 * s {
        let t_dist = min_safe_dist + 46.0 * s;
        let t1 = Vec2::new(
            (cursor_vis.x - dir.y * t_dist).clamp(min_x, max_x),
            (cursor_vis.y + dir.x * t_dist).clamp(min_y, floor_y),
        );
        let t2 = Vec2::new(
            (cursor_vis.x + dir.y * t_dist).clamp(min_x, max_x),
            (cursor_vis.y - dir.x * t_dist).clamp(min_y, floor_y),
        );
        cand = if t1.distance_squared(cursor_vis) >= t2.distance_squared(cursor_vis) {
            t1
        } else {
            t2
        };
    }
    cand
}

// =========================================================================
// 单元测试
// =========================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn base_input() -> LifeTickInput {
        LifeTickInput {
            cat_pos: Vec2::new(600.0, 900.0),
            scale: 1.0,
            work_area: LifeRect::new(0.0, 0.0, 1920.0, 1040.0),
            cursor_pos: Vec2::new(480.0, 860.0),
            ..LifeTickInput::default()
        }
    }

    #[test]
    fn rest_telegraph_cancels_softly_when_petted_and_strolls_diagonally() {
        let mut machine = CatLifeMachine::with_seed(42);
        let mut input = base_input();
        input.cat_idle_secs = 120.0;

        // 触发打哈欠前摇。
        let out = machine.tick(0.016, &input);
        assert!(matches!(machine.mode(), LifeMode::RestTelegraph { .. }));
        assert!(out.owns_cat);
        assert_eq!(out.pose_hint, LifePoseHint::Stretch);

        // 前摇期间抚摸猫头 -> 心软取消并留下！
        let mut pet_input = input;
        pet_input.petting_head = true;
        pet_input.cursor_move_delta = 3.5;
        let out_pet = machine.tick(0.016, &pet_input);
        assert_eq!(machine.mode(), LifeMode::Normal);
        assert_eq!(out_pet.pose_hint, LifePoseHint::WakeUp);
        assert_eq!(out_pet.sound_cue, LifeSoundCue::Purr);

        // 再次触发前摇且不打扰，完整倒计时后应斜向漫步或走猫洞去任务栏（绝非 90° 垂直下落）。
        let mut machine2 = CatLifeMachine::with_seed(42);
        let _ = machine2.tick(0.016, &input);
        let mut left_telegraph = false;
        for _ in 0..150 {
            let step = machine2.tick(0.02, &input);
            match step.mode {
                LifeMode::StrollToRest { target_pos, .. } => {
                    assert!(
                        (target_pos.x - input.cat_pos.x).abs() >= 60.0,
                        "stroll target must be diagonal, got dx={}",
                        target_pos.x - input.cat_pos.x
                    );
                    left_telegraph = true;
                    break;
                }
                LifeMode::PortalHop { .. } => {
                    left_telegraph = true;
                    break;
                }
                _ => {}
            }
        }
        assert!(left_telegraph);
    }

    #[test]
    fn sustained_typing_goes_to_window_ledge_without_telegraph() {
        let mut machine = CatLifeMachine::with_seed(7);
        let mut input = base_input();
        input.is_typing = true;
        input.time_since_last_key = 0.05;
        input.suggested_window_perch = Some(Vec2::new(720.0, 260.0));

        // 连续打字 5.4s 仍保持 Normal。
        for _ in 0..54 {
            let _ = machine.tick(0.1, &input);
        }
        assert_eq!(machine.mode(), LifeMode::Normal);

        // 越过 5.5s 阈值后立刻礼貌前往窗沿（不打哈欠前摇，远距走空间猫洞）。
        let out = machine.tick(0.15, &input);
        assert!(matches!(
            out.mode,
            LifeMode::PortalHop {
                target: RestTarget::WindowLedge,
                ..
            } | LifeMode::StrollToRest {
                target: RestTarget::WindowLedge,
                ..
            }
        ));
    }

    #[test]
    fn liquid_squeeze_and_paper_crush_revive_sequence() {
        let mut machine = CatLifeMachine::with_seed(11);
        let mut input = base_input();
        input.cat_pos = Vec2::new(500.0, 40.0);
        input.window.anchored = true;
        input.window.headroom_px = Some(40.0); // 处于 22..68*scale 区间

        let out_liq = machine.tick(0.016, &input);
        assert!(matches!(out_liq.mode, LifeMode::LiquidSqueeze { .. }));
        assert!(out_liq.force_click_through);
        assert!(out_liq.egg_triggers.contains(&LifeEggTrigger::LiquidPancake));

        // 顶空进一步挤压至 < 22 * scale -> 触发 2D 纸片 Game Over。
        input.window.headroom_px = Some(12.0);
        let out_crush = machine.tick(0.016, &input);
        assert!(matches!(
            out_crush.mode,
            LifeMode::PaperCrush {
                phase: PaperCrushPhase::Freeze,
                ..
            }
        ));
        assert!(out_crush.flat_paper);
        assert!(out_crush.force_click_through);
        assert!(out_crush.egg_triggers.contains(&LifeEggTrigger::PaperGameOver));

        // 推进完整 Freeze -> FlutterFall -> CreamBoom -> AngelRevive 流程。
        let mut saw_flutter = false;
        let mut saw_boom = false;
        let mut saw_angel = false;
        let mut revived = false;
        for _ in 0..200 {
            let step = machine.tick(0.02, &input);
            match step.mode {
                LifeMode::PaperCrush {
                    phase: PaperCrushPhase::FlutterFall,
                    ..
                } => saw_flutter = true,
                LifeMode::PaperCrush {
                    phase: PaperCrushPhase::CreamBoom,
                    ..
                } => saw_boom = true,
                LifeMode::PaperCrush {
                    phase: PaperCrushPhase::AngelRevive,
                    ..
                } => {
                    if step.angel_halo_timer > 0.0 {
                        saw_angel = true;
                    }
                }
                LifeMode::Normal => {
                    revived = true;
                    break;
                }
                _ => {}
            }
        }
        assert!(saw_flutter && saw_boom && saw_angel && revived);
    }

    #[test]
    fn high_speed_window_fling_triggers_parabolic_landing_and_bite_egg() {
        let mut machine = CatLifeMachine::with_seed(99);
        let mut input = base_input();
        input.cat_pos = Vec2::new(600.0, 260.0);
        input.cursor_pos = Vec2::new(760.0, 990.0);
        input.window.anchored = true;
        input.window.headroom_px = Some(260.0);
        input.window.window_vel = Vec2::new(1900.0, -80.0);
        input.window.window_net_drag_px = 95.0;

        let start = machine.tick(0.016, &input);
        assert!(matches!(
            start.mode,
            LifeMode::FlingBite {
                phase: FlingPhase::Airborne,
                ..
            }
        ));
        assert!(start.angry_puff);

        // 脱离窗口后推进抛物线落地 -> 蹲伏 -> 冲刺 -> 回头轻咬触发 FlingBite 彩蛋。
        input.window.anchored = false;
        input.window.window_vel = Vec2::ZERO;
        input.window.window_net_drag_px = 0.0;

        let mut saw_bite_egg = false;
        let mut returned_normal = false;
        for _ in 0..350 {
            let step = machine.tick(0.02, &input);
            if let Some(next_pos) = step.position_override {
                input.cat_pos = next_pos;
            }
            if step.egg_triggers.contains(&LifeEggTrigger::FlingBite) {
                saw_bite_egg = true;
            }
            if step.mode == LifeMode::Normal {
                returned_normal = true;
                break;
            }
        }
        assert!(saw_bite_egg, "expected FlingBite easter egg");
        assert!(returned_normal, "expected clean return to Normal");
    }

    #[test]
    fn quiet_pinned_cat_bed_is_immune_to_mouse_shake_timeout_and_welcome_back() {
        let mut machine = CatLifeMachine::with_seed(123);
        let seat = Vec2::new(1520.0, 985.0);
        let bed = CatBedInput {
            enabled: true,
            center: seat,
            width: 140.0,
            slot_positions: [Some(seat), None],
            slot_occupied: [false, false],
            magnet_hover: false,
            magnet_drop_slot: Some(0),
            bed_poked: false,
        };
        let mut input = base_input();
        input.cat_bed = bed;

        // 磁吸安静收纳入窝。
        let first = machine.tick(0.016, &input);
        assert!(machine.is_quiet_pinned());
        assert_eq!(first.pose_hint, LifePoseHint::WindowPeek);
        assert_eq!(first.position_override, Some(seat));
        assert!(first.egg_triggers.contains(&LifeEggTrigger::CatBoxPlay));

        // 移鼠晃鼠 + 超过 18s 转睡 + 超过 42s 超时 + 超过 180s 回归迎接：全程绝不踢出！
        input.cat_bed.magnet_drop_slot = None;
        input.cursor_pos = seat + Vec2::new(20.0, 0.0);
        input.cursor_move_delta = 30.0;
        input.cursor_speed = 950.0;
        let mut saw_sleep = false;
        for _ in 0..180 {
            let step = machine.tick(0.25, &input);
            assert!(machine.is_quiet_pinned(), "quiet_pinned cat must stay in bed");
            if let LifeMode::InCatBed { inside_secs, .. } = step.mode {
                if inside_secs >= 20.0 && step.pose_hint == LifePoseHint::Sleep {
                    saw_sleep = true;
                }
            }
        }
        assert!(saw_sleep, "expected smooth transition to Sleep after 18s+1.6s");
        // 模拟 185s 离座后用户猛动鼠标返回：仍绝对跳过 WelcomeBack！
        input.cursor_move_delta = 0.0;
        input.cursor_speed = 0.0;
        input.any_input_event = false;
        let _ = machine.tick(0.25, &input);
        for _ in 0..800 {
            let _ = machine.tick(0.25, &input);
        }
        assert!(machine.global_idle_secs() >= 180.0);

        input.cursor_move_delta = 25.0;
        input.any_input_event = true;
        let after_return = machine.tick(0.016, &input);
        assert!(
            matches!(
                after_return.mode,
                LifeMode::InCatBed {
                    quiet_pinned: true,
                    ..
                }
            ),
            "WelcomeBack must never evict a quiet_pinned cat"
        );
    }

    #[test]
    fn edge_peekaboo_uses_spatial_portal_and_never_dashes_across_screen() {
        let mut machine = CatLifeMachine::with_seed(2026);
        let mut input = base_input();
        input.cat_pos = Vec2::new(960.0, 920.0);
        machine.trigger_edge_peekaboo(input.cat_pos, input.work_area, input.scale);

        let mut saw_dive_portal = false;
        let mut saw_vanish = false;
        let mut saw_peek = false;
        let mut saw_caught = false;
        let mut saw_bottom_portal = false;
        let mut finished = false;

        for _ in 0..450 {
            let step = machine.tick(0.02, &input);
            match step.mode {
                LifeMode::EdgePeekaboo {
                    phase: PeekabooPhase::DiveIn,
                    ..
                } => {
                    if step.portal_active {
                        saw_dive_portal = true;
                        assert_eq!(step.position_override, Some(Vec2::new(960.0, 920.0)));
                    } else if !step.cat_visible {
                        saw_vanish = true;
                    }
                }
                LifeMode::EdgePeekaboo {
                    phase: PeekabooPhase::Peeking,
                    timer,
                    ..
                } => {
                    saw_peek = true;
                    if let Some(p) = step.position_override {
                        // 探头必在左右屏幕边缘外侧/沿边，绝不在屏幕中间横穿！
                        assert!(p.x < 60.0 || p.x > 1860.0, "unexpected mid-screen peek x={}", p.x);
                        if timer > 0.35 {
                            input.cursor_pos = p;
                        }
                    }
                }
                LifeMode::EdgePeekaboo {
                    phase: PeekabooPhase::CaughtHide,
                    ..
                } => {
                    saw_caught = true;
                    if step.egg_triggers.contains(&LifeEggTrigger::EdgePeekaboo) {
                        input.cursor_pos = Vec2::new(960.0, 500.0);
                    }
                }
                LifeMode::EdgePeekaboo {
                    phase: PeekabooPhase::RetractAndPortalOut,
                    ..
                } => {
                    if step.portal_active {
                        saw_bottom_portal = true;
                        if let Some(p) = step.position_override {
                            assert!(p.y > 950.0, "return portal must open near bottom taskbar");
                        }
                    }
                }
                LifeMode::Normal => {
                    finished = true;
                    break;
                }
                _ => {}
            }
        }

        assert!(saw_dive_portal && saw_vanish && saw_peek && saw_caught && saw_bottom_portal && finished);
    }

    #[test]
    fn corner_shoo_standby_entry_exit_and_shoo_disabled_guard() {
        let mut machine = CatLifeMachine::with_seed(101);
        let mut input = base_input();

        // shoo_enabled = false 时绝不因 shoo_triggered 进入 CornerShoo。
        input.shoo_enabled = false;
        input.shoo_triggered = true;
        let out_disabled = machine.tick(0.016, &input);
        assert_eq!(out_disabled.mode, LifeMode::Normal);
        assert!(!machine.is_in_corner_shoo());

        // shoo_enabled = true && shoo_triggered = true -> 进入 CornerShoo 并跑向远离光标的底角。
        input.shoo_enabled = true;
        let out_shoo = machine.tick(0.016, &input);
        assert!(machine.is_in_corner_shoo());
        assert!(!machine.is_in_self_play());
        assert!(matches!(out_shoo.mode, LifeMode::CornerShoo { .. }));
        assert!(out_shoo.velocity_override.is_some_and(|v| v.x.abs() > 10.0));

        // 推进到角落后趴下待机。
        input.shoo_triggered = false;
        let mut arrived = false;
        for _ in 0..400 {
            let step = machine.tick(0.04, &input);
            if let Some(p) = step.position_override {
                input.cat_pos = p;
            }
            if step.pose_hint == LifePoseHint::LieDown {
                arrived = true;
                break;
            }
        }
        assert!(arrived, "cat should reach corner and lie down");
        assert!(machine.is_in_corner_shoo());

        // 摸头立刻原谅回到 Normal！
        input.petting_head = true;
        input.cursor_move_delta = 3.0;
        let out_forgive = machine.tick(0.016, &input);
        assert_eq!(out_forgive.mode, LifeMode::Normal);
        assert!(!machine.is_in_corner_shoo());
        assert_eq!(out_forgive.pose_hint, LifePoseHint::WakeUp);

        // 手动触发专注待机 + 显式 recall_from_standby 召回。
        machine.trigger_corner_standby(input.work_area, input.scale);
        assert!(machine.is_in_corner_shoo());
        machine.recall_from_standby(input.personality);
        assert!(!machine.is_in_corner_shoo());
        assert_eq!(machine.mode(), LifeMode::Normal);
    }

    #[test]
    fn window_detached_clears_perched_and_liquid_even_when_unanchored() {
        let mut machine = CatLifeMachine::with_seed(55);
        let mut input = base_input();

        // 手动落窗立即切入 PerchedWindow，上推窗口触发颠跳！
        machine.enter_window_perch(input.personality);
        assert!(matches!(machine.mode(), LifeMode::PerchedWindow { .. }));
        assert!(machine.is_in_self_play());

        input.window.anchored = true;
        input.window.headroom_px = Some(200.0);
        input.window.popped_up = true;
        input.window.window_vel = Vec2::new(0.0, -600.0);
        let pop_out = machine.tick(0.016, &input);
        assert!(pop_out.egg_triggers.contains(&LifeEggTrigger::WindowPopUp));
        if let LifeMode::PerchedWindow {
            anchored_hop_vy, ..
        } = machine.mode()
        {
            assert!(anchored_hop_vy < 0.0, "window pop should launch upward hop");
        } else {
            panic!("expected PerchedWindow after pop");
        }

        // [P1-17] 脱锚瞬间 anchored=false && detached=true，必须立刻退出 PerchedWindow！
        input.window.anchored = false;
        input.window.popped_up = false;
        input.window.window_vel = Vec2::ZERO;
        input.window.detached = true;
        let det_out = machine.tick(0.016, &input);
        assert_eq!(det_out.mode, LifeMode::Normal);
        assert!(det_out.should_detach_anchor);

        // 同理：在 LiquidSqueeze 下突然 anchored=false && detached=true，绝不卡死！
        input.window.anchored = true;
        input.window.detached = false;
        input.window.headroom_px = Some(42.0);
        let liq_out = machine.tick(0.016, &input);
        assert!(matches!(liq_out.mode, LifeMode::LiquidSqueeze { .. }));

        input.window.anchored = false;
        input.window.detached = true;
        let det_liq = machine.tick(0.016, &input);
        assert_eq!(det_liq.mode, LifeMode::Normal);
        assert!(det_liq.should_detach_anchor);

        // [P1-18] 关闭 window_perch_enabled 时立刻取消窗沿并返回 true。
        machine.enter_window_perch(input.personality);
        assert!(machine.on_window_perch_disabled(input.personality));
        assert_eq!(machine.mode(), LifeMode::Normal);
        assert!(!machine.on_window_perch_disabled(input.personality));
    }

    #[test]
    fn reserved_bed_slot_tracks_travel_reassigns_and_stroll_outputs_horizontal_vel() {
        let mut machine = CatLifeMachine::with_seed(77);
        let mut input = base_input();
        let slot0 = Vec2::new(720.0, 960.0);
        let slot1 = Vec2::new(820.0, 960.0);
        input.cat_pos = Vec2::new(520.0, 900.0);
        input.cat_bed = CatBedInput {
            enabled: true,
            center: Vec2::new(770.0, 960.0),
            width: 180.0,
            slot_positions: [Some(slot0), Some(slot1)],
            slot_occupied: [true, false],
            magnet_hover: false,
            magnet_drop_slot: None,
            bed_poked: true,
        };

        // 轻点猫窝吸引猫前往 1 号空位，途中 reserved_bed_slot() 必须提前占座 1 号位！
        let step1 = machine.tick(0.016, &input);
        assert!(matches!(
            step1.mode,
            LifeMode::StrollToRest {
                target: RestTarget::CatBed { slot: 1 },
                ..
            }
        ));
        assert_eq!(machine.reserved_bed_slot(), Some(1));
        // [P1-29] StrollToRest 输出真实非零水平速度避免平移滑行。
        assert!(
            step1.velocity_override.is_some_and(|v| v.x > 40.0),
            "expected real horizontal walk velocity, got {:?}",
            step1.velocity_override
        );

        // [P1-26] 双切单时重分配槽位到 0 号位。
        machine.reassign_bed_slot(0);
        assert_eq!(machine.reserved_bed_slot(), Some(0));
        input.cat_bed.bed_poked = false;
        input.cat_bed.slot_occupied = [false, false];
        let step2 = machine.tick(0.016, &input);
        assert!(matches!(
            step2.mode,
            LifeMode::StrollToRest {
                target: RestTarget::CatBed { slot: 0 },
                ..
            }
        ));
    }

    #[test]
    fn clear_anger_only_exits_fling_bite_without_wiping_other_modes() {
        let mut machine = CatLifeMachine::with_seed(88);
        let mut input = base_input();

        // 1) 在安静入窝时调 clear_anger_only() 绝不洗掉入窝状态。
        machine.pin_into_cat_bed(0);
        machine.clear_anger_only();
        assert!(machine.is_quiet_pinned());

        // 2) 在专注待机时调 clear_anger_only() 绝不洗掉待机状态。
        machine.trigger_corner_standby(input.work_area, input.scale);
        machine.clear_anger_only();
        assert!(machine.is_in_corner_shoo());

        // 3) 在 FlingBite 生气追咬时调 clear_anger_only() 精准消气回 Normal！
        machine.recall_from_standby(input.personality);
        input.fling_launch_vel = Some(Vec2::new(900.0, -200.0));
        let flung = machine.tick(0.016, &input);
        assert!(matches!(flung.mode, LifeMode::FlingBite { .. }));
        assert!(flung.should_detach_anchor);

        machine.clear_anger_only();
        assert_eq!(machine.mode(), LifeMode::Normal);
    }

    #[test]
    fn travel_window_invalid_falls_back_to_taskbar_and_peekaboo_rot_signs_match() {
        // 赴窗途中窗口失效 -> 自动安全回退当前屏任务栏，且记录的 target_window_hwnd 同步清空。
        let mut machine = CatLifeMachine::with_seed(19);
        let mut input = base_input();
        input.is_typing = true;
        input.last_valid_key_age_secs = 0.05;
        input.suggested_window_perch = Some(Vec2::new(720.0, 260.0));
        input.target_window_hwnd = Some(0x1234_isize);
        input.window_target_valid = true;

        for _ in 0..56 {
            let _ = machine.tick(0.1, &input);
        }
        assert!(matches!(
            machine.mode(),
            LifeMode::PortalHop {
                target: RestTarget::WindowLedge,
                ..
            } | LifeMode::StrollToRest {
                target: RestTarget::WindowLedge,
                ..
            }
        ));
        assert_eq!(machine.travel_target_hwnd(), Some(0x1234_isize));

        // 窗口突然最小化/关闭（window_target_valid = false）-> 立即安全改道回退任务栏！
        input.window_target_valid = false;
        let fb = machine.tick(0.02, &input);
        assert!(matches!(
            fb.mode,
            LifeMode::PortalHop {
                target: RestTarget::Taskbar,
                ..
            } | LifeMode::StrollToRest {
                target: RestTarget::Taskbar,
                ..
            }
        ));
        assert_eq!(machine.travel_target_hwnd(), None);

        // [实机 P1-A] 核实 EdgePeekaboo 左屏 +82°、右屏 -82° 符号。
        let mut saw_left = false;
        let mut saw_right = false;
        for seed in 1..40u64 {
            let mut m = CatLifeMachine::with_seed(seed);
            let inp = base_input();
            m.trigger_edge_peekaboo(inp.cat_pos, inp.work_area, inp.scale);
            let side = match m.mode() {
                LifeMode::EdgePeekaboo { side, .. } => side,
                _ => continue,
            };
            for _ in 0..40 {
                let st = m.tick(0.03, &inp);
                if matches!(
                    st.mode,
                    LifeMode::EdgePeekaboo {
                        phase: PeekabooPhase::Peeking,
                        ..
                    }
                ) && st.body_rot_deg.abs() > 1.0
                {
                    match side {
                        PeekSide::Left => {
                            assert!(st.body_rot_deg > 0.0 && st.body_rot_deg <= 82.01);
                            saw_left = true;
                        }
                        PeekSide::Right => {
                            assert!(st.body_rot_deg < 0.0 && st.body_rot_deg >= -82.01);
                            saw_right = true;
                        }
                    }
                    break;
                }
            }
            if saw_left && saw_right {
                break;
            }
        }
        assert!(saw_left && saw_right, "expected both left (+82) and right (-82) peek signs");
    }

    #[test]
    fn scale_0_78_headroom_20px_enters_liquid_squeeze_not_paper_crush() {
        let mut machine = CatLifeMachine::with_seed(78);
        let mut input = base_input();
        input.scale = 0.78;
        machine.enter_window_perch(input.personality);

        input.window.anchored = true;
        input.window.maximized = false;
        input.window.headroom_px = Some(20.0); // 22 * 0.78 = 17.16 < 20.0 < 68 * 0.78 = 53.04

        let out = machine.tick(0.016, &input);
        assert!(
            matches!(out.mode, LifeMode::LiquidSqueeze { .. }),
            "20px headroom at scale=0.78 must enter LiquidSqueeze, got {:?}",
            out.mode
        );
        assert!(!out.flat_paper);
        assert!(!out.should_detach_anchor);
    }

    #[test]
    fn autonomous_travel_tracks_moving_window_rect() {
        let mut machine = CatLifeMachine::with_seed(404);
        let mut input = base_input();
        input.cat_pos = Vec2::new(600.0, 500.0);
        input.is_typing = true;
        input.last_valid_key_age_secs = 0.05;
        input.target_window_hwnd = Some(0xBEEF);
        input.window_target_valid = true;
        // Start within stroll range (< 260px) so we verify live StrollToRest target tracking.
        let win_a = LifeRect::new(400.0, 380.0, 800.0, 700.0);
        input.target_window_rect = Some(win_a);
        input.suggested_window_perch = Some(Vec2::new(600.0, 380.0 - 32.0));

        for _ in 0..56 {
            let out = machine.tick(0.1, &input);
            if let Some(p) = out.position_override {
                input.cat_pos = p;
            }
            if matches!(machine.mode(), LifeMode::StrollToRest { .. }) {
                break;
            }
        }
        assert!(matches!(
            machine.mode(),
            LifeMode::StrollToRest {
                target: RestTarget::WindowLedge,
                ..
            }
        ));

        // Window moves right by +240px and up by -40px while cat is strolling!
        let win_b = LifeRect::new(640.0, 340.0, 1040.0, 660.0);
        input.target_window_rect = Some(win_b);
        input.suggested_window_perch = Some(Vec2::new(840.0, 340.0 - 32.0));

        for _ in 0..160 {
            let out = machine.tick(0.03, &input);
            if let Some(p) = out.position_override {
                input.cat_pos = p;
            }
            if matches!(machine.mode(), LifeMode::PerchedWindow { .. }) {
                break;
            }
        }
        assert!(matches!(machine.mode(), LifeMode::PerchedWindow { .. }));
        assert!(
            (input.cat_pos.x - 840.0).abs() <= 14.0 && (input.cat_pos.y - 308.0).abs() <= 14.0,
            "expected cat to track moved window top (840, 308), landed at {:?}",
            input.cat_pos
        );
    }

    #[test]
    fn cancel_bed_reservation_clears_en_route_stroll_and_in_bed() {
        let mut machine = CatLifeMachine::with_seed(505);
        let mut input = base_input();
        input.cat_pos = Vec2::new(1280.0, 960.0);
        input.cat_bed.enabled = true;
        input.cat_bed.center = Vec2::new(1500.0, 980.0);
        input.cat_bed.slot_positions = [Some(Vec2::new(1460.0, 980.0)), Some(Vec2::new(1540.0, 980.0))];
        input.cat_bed.slot_occupied = [true, false];
        input.cat_bed.bed_poked = true;

        let out = machine.tick(0.016, &input);
        assert!(matches!(
            out.mode,
            LifeMode::StrollToRest {
                target: RestTarget::CatBed { slot: 1 },
                ..
            }
        ));
        assert_eq!(machine.reserved_bed_slot(), Some(1));

        assert!(machine.cancel_bed_reservation(input.personality));
        assert_eq!(machine.mode(), LifeMode::Normal);
        assert_eq!(machine.reserved_bed_slot(), None);
        assert!(!machine.cancel_bed_reservation(input.personality));
    }
}
