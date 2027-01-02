//! 双猫社交协调器（纯 Rust，仅依赖 `glam` 与标准库）。
//!
//! 负责四项低打扰、自然活体感的双猫协作规则：
//! 1. **防重叠社交距离排斥**：日常水平间距 `< 108 * avg_scale`（贴贴小剧场期间自动缩窄至
//!    `54 * avg_scale`）时输出柔和对称的 `separation_push`（px/s 速度级柔推）。
//! 2. **拎一只另一只歪头仰望**：任一只被拎起且另一只空闲时下发 `look_override`，放下后平滑释放。
//! 3. **地面空闲低频小剧场**：双方均地面空闲且距离 `< 260 * avg_scale`，按 `28~55s` 性格加权
//!    随机冷却触发贴贴蹭蹭（3.2s）、互拍一爪（2.4s）或贴贴打盹（6.5s）；任一方被打断立即终止。
//! 4. **打字二重奏**：普通敲键在主猫与搭子猫间交替分配，回车键返回双猫同步盖章。

use glam::Vec2;

/// 默认日常双猫最小水平间距（基准像素，乘以 `avg_scale`）。
pub const DEFAULT_MIN_SPACING: f32 = 108.0;
/// 贴贴小剧场期间允许的亲密最小水平间距（基准像素，乘以 `avg_scale`）。
pub const SKIT_MIN_SPACING: f32 = 54.0;
/// 触发地面小剧场的最大双猫间距（基准像素，乘以 `avg_scale`）。
pub const SKIT_TRIGGER_DIST: f32 = 260.0;
/// 地面小剧场随机冷却下限（秒）。
pub const SKIT_COOLDOWN_MIN_SECS: f32 = 28.0;
/// 地面小剧场随机冷却上限（秒）。
pub const SKIT_COOLDOWN_MAX_SECS: f32 = 55.0;

const SKIT_RETRY_COOLDOWN_SECS: f32 = 6.0;
const SEPARATION_STIFFNESS: f32 = 2.5;
const MAX_SEPARATION_SPEED: f32 = 180.0;
const LOOK_RELEASE_SECS: f32 = 0.45;
const LOOK_RELEASE_FOLLOW_RATE: f32 = 8.0;
const DEFAULT_SEED: u64 = 0x5EED_CA75_D0A1_2026;

/// 参与双猫社交协调的单只猫只读状态快照。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SocialCatSnapshot {
    pub pos: Vec2,
    pub vel: Vec2,
    pub scale: f32,
    pub is_carried: bool,
    pub is_falling: bool,
    pub is_busy: bool,
    pub is_ground_idle: bool,
    pub personality_social_drive: f32,
}

impl Default for SocialCatSnapshot {
    fn default() -> Self {
        Self {
            pos: Vec2::ZERO,
            vel: Vec2::ZERO,
            scale: 1.0,
            is_carried: false,
            is_falling: false,
            is_busy: false,
            is_ground_idle: true,
            personality_social_drive: 0.7,
        }
    }
}

/// 地面双猫社交小剧场类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SocialSkitKind {
    /// 贴贴蹭蹭（3.2s）。
    Nuzzle,
    /// 互拍一爪（2.4s）。
    PlayfulTap,
    /// 靠在一起贴贴打盹（6.5s）。
    CuddleSleep,
}

impl SocialSkitKind {
    /// 返回小剧场的持续时长（秒）。
    pub const fn duration_secs(self) -> f32 {
        match self {
            Self::Nuzzle => 3.2,
            Self::PlayfulTap => 2.4,
            Self::CuddleSleep => 6.5,
        }
    }
}

/// 下发给单只猫的小剧场执行指令。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SocialSkitDirective {
    pub kind: SocialSkitKind,
    pub is_initiator: bool,
    pub partner_pos: Vec2,
    /// 小剧场归一化进度（`0.0..=1.0`）。
    pub progress: f32,
}

/// 下发给单只猫的双猫社交指令。
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SocialCatDirective {
    /// 柔和防重叠推力向量（单位：px/s，供调用方按 `pos += push * dt` 或速度混合施加）。
    pub separation_push: Vec2,
    /// 仰望另一只被拎起猫咪的视线覆盖目标（放下后带短暂平滑释放）。
    pub look_override: Option<Vec2>,
    /// 当前进行中的地面小剧场指令。
    pub active_skit: Option<SocialSkitDirective>,
    /// 当前轮到普通打字敲键拍爪的槽位标记。
    pub duet_allow_tap: bool,
}

/// 打字二重奏槽位分配结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DuetTapSlot {
    pub primary: bool,
    pub partner: bool,
}

#[derive(Debug, Clone, Copy)]
struct ActiveSkit {
    kind: SocialSkitKind,
    initiator_is_a: bool,
    elapsed: f32,
}

#[derive(Debug, Clone, Copy, Default)]
struct LookHold {
    target: Option<Vec2>,
    release_timer: f32,
}

impl LookHold {
    fn update(
        &mut self,
        dt: f32,
        should_watch: bool,
        can_linger: bool,
        target_pos: Vec2,
    ) -> Option<Vec2> {
        if should_watch {
            self.target = Some(target_pos);
            self.release_timer = LOOK_RELEASE_SECS;
            return Some(target_pos);
        }

        if !can_linger {
            self.target = None;
            self.release_timer = 0.0;
            return None;
        }

        if self.release_timer > 0.0 {
            if let Some(prev) = self.target {
                self.release_timer = (self.release_timer - dt).max(0.0);
                if self.release_timer > 0.0 {
                    let alpha = 1.0 - (-LOOK_RELEASE_FOLLOW_RATE * dt).exp();
                    let next = prev.lerp(target_pos, alpha);
                    self.target = Some(next);
                    return Some(next);
                }
            }
        }

        self.target = None;
        self.release_timer = 0.0;
        None
    }
}

/// 双猫社交与协作状态协调器。
#[derive(Debug, Clone)]
pub struct DualCatCoordinator {
    rng_state: u64,
    skit_cooldown: f32,
    active_skit: Option<ActiveSkit>,
    look_a: LookHold,
    look_b: LookHold,
    next_duet_partner: bool,
}

impl Default for DualCatCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

impl DualCatCoordinator {
    /// 使用默认随机种子创建协调器，初始小剧场冷却落在 `28~55s` 区间内。
    pub fn new() -> Self {
        Self::with_seed(DEFAULT_SEED)
    }

    /// 使用指定随机种子创建可复现的协调器（便于测试与回放）。
    pub fn with_seed(seed: u64) -> Self {
        let mut coord = Self {
            rng_state: if seed == 0 { DEFAULT_SEED } else { seed },
            skit_cooldown: 0.0,
            active_skit: None,
            look_a: LookHold::default(),
            look_b: LookHold::default(),
            next_duet_partner: false,
        };
        coord.skit_cooldown = coord.roll_skit_cooldown(0.7, 0.7);
        coord
    }

    /// 推进一帧双猫社交状态，分别返回主猫（A）与搭子猫（B）的指令。
    pub fn update(
        &mut self,
        dt: f32,
        cat_a: &SocialCatSnapshot,
        cat_b: &SocialCatSnapshot,
    ) -> (SocialCatDirective, SocialCatDirective) {
        let dt = if dt.is_finite() && dt > 0.0 { dt } else { 0.0 };
        let scale_a = if cat_a.scale.is_finite() {
            cat_a.scale.max(0.1)
        } else {
            1.0
        };
        let scale_b = if cat_b.scale.is_finite() {
            cat_b.scale.max(0.1)
        } else {
            1.0
        };
        let avg_scale = 0.5 * (scale_a + scale_b);

        // 1. 先推进地面小剧场状态机，确保活跃帧立刻缩窄防重叠间距。
        let (skit_a, skit_b) = self.step_skit(dt, avg_scale, cat_a, cat_b);

        // 2. 柔和对称防重叠排斥（贴贴小剧场期间自动从 108 缩窄至 54 * avg_scale）。
        let min_spacing = if self.active_skit.is_some() {
            SKIT_MIN_SPACING * avg_scale
        } else {
            DEFAULT_MIN_SPACING * avg_scale
        };
        let (sep_a, sep_b) = compute_separation_push(cat_a, cat_b, avg_scale, min_spacing);

        // 3. 拎一只时另一只歪头仰望，放下后平滑释放。
        let a_can_watch = !cat_a.is_carried && !cat_a.is_busy && !cat_a.is_falling;
        let b_can_watch = !cat_b.is_carried && !cat_b.is_busy && !cat_b.is_falling;
        let look_a = self
            .look_a
            .update(dt, cat_b.is_carried && a_can_watch, a_can_watch, cat_b.pos);
        let look_b = self
            .look_b
            .update(dt, cat_a.is_carried && b_can_watch, b_can_watch, cat_a.pos);

        // 4. 输出当前普通敲键轮换资格。
        let dir_a = SocialCatDirective {
            separation_push: sep_a,
            look_override: look_a,
            active_skit: skit_a,
            duet_allow_tap: !self.next_duet_partner,
        };
        let dir_b = SocialCatDirective {
            separation_push: sep_b,
            look_override: look_b,
            active_skit: skit_b,
            duet_allow_tap: self.next_duet_partner,
        };
        (dir_a, dir_b)
    }

    /// 分配一次打字二重奏拍爪槽位。
    ///
    /// - 普通敲键（`is_enter == false`）：在主猫与搭子猫之间严格交替；
    /// - 回车键（`is_enter == true`）：同时返回双猫盖章，且不打乱后续普通敲键轮换顺序。
    pub fn next_duet_tap_slot(&mut self, is_enter: bool) -> DuetTapSlot {
        if is_enter {
            return DuetTapSlot {
                primary: true,
                partner: true,
            };
        }
        let slot = if self.next_duet_partner {
            DuetTapSlot {
                primary: false,
                partner: true,
            }
        } else {
            DuetTapSlot {
                primary: true,
                partner: false,
            }
        };
        self.next_duet_partner = !self.next_duet_partner;
        slot
    }

    /// 外部事件（例如用户摸头、开启逗猫棒/猫条、隐藏窗口）主动终止当前小剧场并清理凝视释放计时。
    pub fn cancel_skit(&mut self, drive_a: f32, drive_b: f32) {
        self.look_a = LookHold::default();
        self.look_b = LookHold::default();
        if self.active_skit.take().is_some() {
            self.skit_cooldown = self.roll_skit_cooldown(drive_a, drive_b);
        }
    }

    /// 彻底重置双猫社交瞬态（关闭双猫模式时调用，清除小剧场与旧凝视释放计时）。
    pub fn reset_all(&mut self, drive_a: f32, drive_b: f32) {
        self.active_skit = None;
        self.look_a = LookHold::default();
        self.look_b = LookHold::default();
        self.skit_cooldown = self.roll_skit_cooldown(drive_a, drive_b);
    }

    /// 查询当前是否处于小剧场中。
    pub fn active_skit_kind(&self) -> Option<SocialSkitKind> {
        self.active_skit.map(|s| s.kind)
    }

    /// 查询距离下一次允许触发小剧场的剩余冷却秒数。
    pub fn skit_cooldown_remaining(&self) -> f32 {
        self.skit_cooldown
    }

    fn step_skit(
        &mut self,
        dt: f32,
        avg_scale: f32,
        cat_a: &SocialCatSnapshot,
        cat_b: &SocialCatSnapshot,
    ) -> (Option<SocialSkitDirective>, Option<SocialSkitDirective>) {
        let both_idle = is_skit_eligible(cat_a) && is_skit_eligible(cat_b);
        let drive_a = sanitize_drive(cat_a.personality_social_drive);
        let drive_b = sanitize_drive(cat_b.personality_social_drive);

        if let Some(mut skit) = self.active_skit {
            if !both_idle {
                self.active_skit = None;
                self.skit_cooldown = self.roll_skit_cooldown(drive_a, drive_b);
                return (None, None);
            }

            skit.elapsed += dt;
            let duration = skit.kind.duration_secs();
            if skit.elapsed >= duration {
                self.active_skit = None;
                self.skit_cooldown = self.roll_skit_cooldown(drive_a, drive_b);
                return (None, None);
            }

            self.active_skit = Some(skit);
            let progress = (skit.elapsed / duration).clamp(0.0, 1.0);
            return make_skit_pair(skit.kind, skit.initiator_is_a, cat_a.pos, cat_b.pos, progress);
        }

        if !both_idle {
            return (None, None);
        }

        self.skit_cooldown -= dt;
        if self.skit_cooldown > 0.0 {
            return (None, None);
        }

        let max_dist = SKIT_TRIGGER_DIST * avg_scale;
        if cat_a.pos.distance(cat_b.pos) >= max_dist {
            self.skit_cooldown = SKIT_RETRY_COOLDOWN_SECS;
            return (None, None);
        }

        let kind = self.pick_skit_kind(drive_a, drive_b);
        let initiator_is_a = self.pick_initiator_is_a(drive_a, drive_b);
        self.active_skit = Some(ActiveSkit {
            kind,
            initiator_is_a,
            elapsed: 0.0,
        });
        make_skit_pair(kind, initiator_is_a, cat_a.pos, cat_b.pos, 0.0)
    }

    fn roll_skit_cooldown(&mut self, drive_a: f32, drive_b: f32) -> f32 {
        let drive_factor = (0.5 * (sanitize_drive(drive_a) + sanitize_drive(drive_b))).clamp(0.0, 1.0);
        let bias = 1.0 - drive_factor;
        let roll = self.next_unit_f32();
        let t = (0.65 * roll + 0.35 * bias).clamp(0.0, 1.0);
        SKIT_COOLDOWN_MIN_SECS + t * (SKIT_COOLDOWN_MAX_SECS - SKIT_COOLDOWN_MIN_SECS)
    }

    fn pick_skit_kind(&mut self, drive_a: f32, drive_b: f32) -> SocialSkitKind {
        let mean_drive = (0.5 * (drive_a + drive_b)).clamp(0.0, 1.0);
        let w_nuzzle = 0.40 + 0.30 * mean_drive;
        let w_tap = 0.15 + 0.45 * mean_drive;
        let w_sleep = 0.45 - 0.10 * mean_drive;
        let total = w_nuzzle + w_tap + w_sleep;
        let r = self.next_unit_f32() * total;
        if r < w_nuzzle {
            SocialSkitKind::Nuzzle
        } else if r < w_nuzzle + w_tap {
            SocialSkitKind::PlayfulTap
        } else {
            SocialSkitKind::CuddleSleep
        }
    }

    fn pick_initiator_is_a(&mut self, drive_a: f32, drive_b: f32) -> bool {
        let total = drive_a + drive_b;
        if total <= 1e-4 {
            return self.next_unit_f32() < 0.5;
        }
        self.next_unit_f32() * total < drive_a
    }

    fn next_unit_f32(&mut self) -> f32 {
        // SplitMix64：零依赖、周期长、分布均匀，适合无 std::rand 的轻量状态机。
        self.rng_state = self.rng_state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.rng_state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        ((z >> 40) as f32) / ((1u32 << 24) as f32)
    }
}

fn is_skit_eligible(cat: &SocialCatSnapshot) -> bool {
    cat.is_ground_idle && !cat.is_carried && !cat.is_falling && !cat.is_busy
}

fn sanitize_drive(drive: f32) -> f32 {
    if drive.is_finite() {
        drive.clamp(0.0, 1.0)
    } else {
        0.5
    }
}

fn make_skit_pair(
    kind: SocialSkitKind,
    initiator_is_a: bool,
    pos_a: Vec2,
    pos_b: Vec2,
    progress: f32,
) -> (Option<SocialSkitDirective>, Option<SocialSkitDirective>) {
    (
        Some(SocialSkitDirective {
            kind,
            is_initiator: initiator_is_a,
            partner_pos: pos_b,
            progress,
        }),
        Some(SocialSkitDirective {
            kind,
            is_initiator: !initiator_is_a,
            partner_pos: pos_a,
            progress,
        }),
    )
}

fn compute_separation_push(
    cat_a: &SocialCatSnapshot,
    cat_b: &SocialCatSnapshot,
    avg_scale: f32,
    min_spacing: f32,
) -> (Vec2, Vec2) {
    let dx = cat_b.pos.x - cat_a.pos.x;
    let dx_abs = dx.abs();
    if dx_abs >= min_spacing {
        return (Vec2::ZERO, Vec2::ZERO);
    }

    // 纵向相隔较远（例如一只在顶栏/窗沿，一只在任务栏）时不强行左右排斥。
    let vertical_band = min_spacing * 0.9;
    let dy_abs = (cat_b.pos.y - cat_a.pos.y).abs();
    if dy_abs >= vertical_band {
        return (Vec2::ZERO, Vec2::ZERO);
    }

    let overlap = min_spacing - dx_abs;
    let vertical_fade = (1.0 - dy_abs / vertical_band).clamp(0.0, 1.0);
    let max_speed = MAX_SEPARATION_SPEED * avg_scale;
    let mag = (overlap * 0.5 * SEPARATION_STIFFNESS * vertical_fade).min(max_speed);
    let dir_x = if dx_abs > 1e-3 { dx.signum() } else { 1.0 };

    // 被拎起的一方不接受排斥推力，避免与鼠标拖拽打架；其余情况严格对称分离。
    if cat_a.is_carried && !cat_b.is_carried {
        (Vec2::ZERO, Vec2::new(dir_x * mag, 0.0))
    } else if cat_b.is_carried && !cat_a.is_carried {
        (Vec2::new(-dir_x * mag, 0.0), Vec2::ZERO)
    } else if cat_a.is_carried && cat_b.is_carried {
        (Vec2::ZERO, Vec2::ZERO)
    } else {
        (Vec2::new(-dir_x * mag, 0.0), Vec2::new(dir_x * mag, 0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn idle_cat(x: f32, y: f32) -> SocialCatSnapshot {
        SocialCatSnapshot {
            pos: Vec2::new(x, y),
            ..SocialCatSnapshot::default()
        }
    }

    #[test]
    fn separation_push_is_soft_symmetric_and_respects_spacing() {
        let mut coord = DualCatCoordinator::with_seed(42);

        // 恰好达到安全间距：零推力。
        let a_far = idle_cat(100.0, 500.0);
        let b_far = idle_cat(208.0, 500.0);
        let (da, db) = coord.update(1.0 / 60.0, &a_far, &b_far);
        assert_eq!(da.separation_push, Vec2::ZERO);
        assert_eq!(db.separation_push, Vec2::ZERO);

        // 近距重叠：严格对称反向、幅值温和受上限保护。
        let a_close = idle_cat(100.0, 500.0);
        let b_close = idle_cat(140.0, 500.0);
        let (da, db) = coord.update(1.0 / 60.0, &a_close, &b_close);
        assert!(da.separation_push.x < 0.0);
        assert!(db.separation_push.x > 0.0);
        assert!((da.separation_push + db.separation_push).length() < 1e-4);
        assert!(da.separation_push.x.abs() <= MAX_SEPARATION_SPEED);

        // 完全重合时仍给出确定性对称脱离方向。
        let a_same = idle_cat(200.0, 500.0);
        let b_same = idle_cat(200.0, 500.0);
        let (da, db) = coord.update(1.0 / 60.0, &a_same, &b_same);
        assert!(da.separation_push.x < 0.0);
        assert!(db.separation_push.x > 0.0);
        assert!((da.separation_push + db.separation_push).length() < 1e-4);

        // 纵向相隔很远（如不同桌面高度）不误推。
        let a_high = idle_cat(100.0, 100.0);
        let b_low = idle_cat(100.0, 500.0);
        let (da, db) = coord.update(1.0 / 60.0, &a_high, &b_low);
        assert_eq!(da.separation_push, Vec2::ZERO);
        assert_eq!(db.separation_push, Vec2::ZERO);
    }

    #[test]
    fn carried_cat_triggers_look_override_with_smooth_release() {
        let mut coord = DualCatCoordinator::with_seed(7);
        let mut cat_a = idle_cat(300.0, 220.0);
        cat_a.is_carried = true;
        let cat_b = idle_cat(360.0, 520.0);

        let (da, db) = coord.update(1.0 / 60.0, &cat_a, &cat_b);
        assert_eq!(da.look_override, None);
        assert_eq!(db.look_override, Some(cat_a.pos));

        // 放下猫 A 后短时间内平滑释放（仍短暂注视并向落点过渡）。
        cat_a.is_carried = false;
        cat_a.pos = Vec2::new(305.0, 510.0);
        let (_, db_mid) = coord.update(0.15, &cat_a, &cat_b);
        assert!(db_mid.look_override.is_some());
        let mid = db_mid.look_override.unwrap();
        assert!(mid.y > 220.0 && mid.y < 510.0);

        // 超过释放时长后完全清除覆盖。
        let (_, db_end) = coord.update(0.50, &cat_a, &cat_b);
        assert_eq!(db_end.look_override, None);

        // 反向场景：猫 B 被拎起且猫 A 忙碌时，猫 A 不应强制仰望。
        let mut busy_a = idle_cat(300.0, 520.0);
        busy_a.is_busy = true;
        let mut carried_b = idle_cat(350.0, 200.0);
        carried_b.is_carried = true;
        let (da_busy, _) = coord.update(1.0 / 60.0, &busy_a, &carried_b);
        assert_eq!(da_busy.look_override, None);
    }

    #[test]
    fn social_skit_triggers_narrows_spacing_and_cancels_on_interrupt() {
        let mut coord = DualCatCoordinator::with_seed(123);
        let initial_cd = coord.skit_cooldown_remaining();
        assert!((SKIT_COOLDOWN_MIN_SECS..=SKIT_COOLDOWN_MAX_SECS).contains(&initial_cd));

        // 两只猫相距 70px（小于日常 108px，但大于小剧场 54px）。
        let a = idle_cat(100.0, 500.0);
        let b = idle_cat(170.0, 500.0);

        // 未到冷却前仍保持日常防重叠推力。
        let (da_pre, db_pre) = coord.update(1.0, &a, &b);
        assert!(da_pre.active_skit.is_none());
        assert!(da_pre.separation_push.x < 0.0);
        assert!(db_pre.separation_push.x > 0.0);

        // 推进至冷却归零后触发小剧场，且最小间距自动缩窄至 54px（70px 不再排斥！）。
        let (da_start, db_start) = coord.update(initial_cd, &a, &b);
        let skit_a = da_start.active_skit.expect("skit should trigger for cat A");
        let skit_b = db_start.active_skit.expect("skit should trigger for cat B");
        assert_eq!(skit_a.kind, skit_b.kind);
        assert_ne!(skit_a.is_initiator, skit_b.is_initiator);
        assert_eq!(skit_a.partner_pos, b.pos);
        assert_eq!(skit_b.partner_pos, a.pos);
        assert_eq!(skit_a.progress, 0.0);
        assert_eq!(da_start.separation_push, Vec2::ZERO);
        assert_eq!(db_start.separation_push, Vec2::ZERO);

        // 若距离 < 54px，即使在小剧场中仍保留柔和防穿模推力。
        let b_very_close = idle_cat(130.0, 500.0);
        let (da_mid, db_mid) = coord.update(0.25, &a, &b_very_close);
        assert!(da_mid.active_skit.is_some());
        assert!(da_mid.active_skit.unwrap().progress > 0.0);
        assert!(da_mid.separation_push.x < 0.0);
        assert!(db_mid.separation_push.x > 0.0);

        // 任一猫脱离地面空闲（被抚摸/拎起/追鼠）立刻干净终止小剧场并重置冷却。
        let mut a_interrupted = a;
        a_interrupted.is_ground_idle = false;
        let (da_cancel, db_cancel) = coord.update(0.1, &a_interrupted, &b);
        assert!(da_cancel.active_skit.is_none());
        assert!(db_cancel.active_skit.is_none());
        let next_cd = coord.skit_cooldown_remaining();
        assert!((SKIT_COOLDOWN_MIN_SECS..=SKIT_COOLDOWN_MAX_SECS).contains(&next_cd));
    }

    #[test]
    fn social_skit_cooldown_respects_distance_and_social_drive_weighting() {
        let mut lively = DualCatCoordinator::with_seed(99);
        let mut aloof = DualCatCoordinator::with_seed(99);

        let a_lively = SocialCatSnapshot {
            pos: Vec2::new(0.0, 0.0),
            personality_social_drive: 1.0,
            ..SocialCatSnapshot::default()
        };
        let b_lively = SocialCatSnapshot {
            pos: Vec2::new(100.0, 0.0),
            personality_social_drive: 1.0,
            ..SocialCatSnapshot::default()
        };
        let a_aloof = SocialCatSnapshot {
            personality_social_drive: 0.0,
            ..a_lively
        };
        let b_aloof = SocialCatSnapshot {
            personality_social_drive: 0.0,
            ..b_lively
        };

        let cd_lively = lively.roll_skit_cooldown(
            a_lively.personality_social_drive,
            b_lively.personality_social_drive,
        );
        let cd_aloof = aloof.roll_skit_cooldown(
            a_aloof.personality_social_drive,
            b_aloof.personality_social_drive,
        );
        assert!((SKIT_COOLDOWN_MIN_SECS..=SKIT_COOLDOWN_MAX_SECS).contains(&cd_lively));
        assert!((SKIT_COOLDOWN_MIN_SECS..=SKIT_COOLDOWN_MAX_SECS).contains(&cd_aloof));
        assert!(cd_lively < cd_aloof);

        // 距离 >= 260 * scale 时不触发，只进入短重试冷却。
        let mut far_coord = DualCatCoordinator::with_seed(2026);
        let far_a = idle_cat(0.0, 0.0);
        let far_b = idle_cat(300.0, 0.0);
        let remain = far_coord.skit_cooldown_remaining();
        let (da, db) = far_coord.update(remain + 0.1, &far_a, &far_b);
        assert!(da.active_skit.is_none());
        assert!(db.active_skit.is_none());
        assert!((far_coord.skit_cooldown_remaining() - SKIT_RETRY_COOLDOWN_SECS).abs() < 1e-4);
    }

    #[test]
    fn duet_tap_slot_alternates_and_enter_stamps_both_cats() {
        let mut coord = DualCatCoordinator::new();
        assert_eq!(
            coord.next_duet_tap_slot(false),
            DuetTapSlot {
                primary: true,
                partner: false
            }
        );
        assert_eq!(
            coord.next_duet_tap_slot(false),
            DuetTapSlot {
                primary: false,
                partner: true
            }
        );
        // 回车键双猫同步盖章，不破坏轮换顺序。
        assert_eq!(
            coord.next_duet_tap_slot(true),
            DuetTapSlot {
                primary: true,
                partner: true
            }
        );
        assert_eq!(
            coord.next_duet_tap_slot(false),
            DuetTapSlot {
                primary: true,
                partner: false
            }
        );
        assert_eq!(
            coord.next_duet_tap_slot(false),
            DuetTapSlot {
                primary: false,
                partner: true
            }
        );
    }

    #[test]
    fn skit_durations_match_specification() {
        assert_eq!(SocialSkitKind::Nuzzle.duration_secs(), 3.2);
        assert_eq!(SocialSkitKind::PlayfulTap.duration_secs(), 2.4);
        assert_eq!(SocialSkitKind::CuddleSleep.duration_secs(), 6.5);
    }
}
