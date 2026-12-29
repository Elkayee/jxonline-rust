//! Framework-independent Auto-Play configuration, runtime state, and decision logic.
//!
//! Zero Bevy dependency so both the Bevy client and headless bots (`#635`) share the exact
//! same configuration schema (`serde`) and per-tick decision rules. Every emitted [`AutoAction`]
//! maps onto an existing player command — Auto grants no extra privileges.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

pub mod storage;

pub const MSG_EMERGENCY_PORTAL: &str =
    "Auto: Sinh lực nguy kịch & hết thuốc — tự dùng Thổ Địa Phù hồi thành!";
pub const MSG_SAFE_ZONE: &str =
    "Auto: Bạn đang trong khu an toàn — hãy ra ngoài thành hoặc đi Xa Phu tới bản đồ luyện công.";

pub const POTION_COOLDOWN_SECS: f32 = 0.85;
pub const BUFF_COOLDOWN_SECS: f32 = 24.0;
pub const BUFF_REFRESH_MARGIN_SECS: f32 = 3.0;
pub const HEAL_COOLDOWN_SECS: f32 = 2.0;
pub const PICKUP_COOLDOWN_SECS: f32 = 0.6;
pub const STUCK_TIMEOUT_SECS: f32 = 4.0;
pub const BLACKLIST_TTL_SECS: f32 = 12.0;
pub const ANCHOR_RETURN_DIST: f32 = 180.0;
pub const PICKUP_MAX_PLAYER_DIST: f32 = 520.0;
pub const PICKUP_MIN_ANCHOR_RADIUS: f32 = 550.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PickupFilter {
    #[default]
    All,
    GoldAndMoney,
    Off,
}

impl PickupFilter {
    pub fn next(self) -> Self {
        match self {
            Self::All => Self::GoldAndMoney,
            Self::GoldAndMoney => Self::Off,
            Self::Off => Self::All,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Tất cả",
            Self::GoldAndMoney => "Hoàng Kim & Tiền",
            Self::Off => "Tắt",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BuffMode {
    /// Buff/aura first, then fight monsters.
    #[default]
    BuffThenFight,
    /// Only cast buffs, curses, auras, and team heals (no monster attacks).
    BuffOnly,
}

impl BuffMode {
    pub fn next(self) -> Self {
        match self {
            Self::BuffThenFight => Self::BuffOnly,
            Self::BuffOnly => Self::BuffThenFight,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::BuffThenFight => "Buff rồi đánh",
            Self::BuffOnly => "Chỉ buff/bùa",
        }
    }
}

/// Serializable Auto-Play settings shared between client and simbot (`#635`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoConfig {
    pub radius: f32,
    pub hp_pct: i32,
    pub mp_pct: i32,
    pub auto_buff: bool,
    // --- Support / Buff / Aura / Team Heal (VLOFFLINE `UiAutoPlay.ini`, #678) ---
    /// `Support1..3`: up to 3 buff/curse skill IDs (`0` = unused).
    pub support_skills: [u16; 3],
    /// `SupportRepeatMs*`: independent repeat interval (ms) for each support slot.
    pub support_repeat_ms: [u32; 3],
    /// `Aura1..3`: up to 3 aura skill IDs to rotate (`0` = unused).
    pub aura_skills: [u16; 3],
    /// `AuraRepeatMs*`: independent repeat interval (ms) for each aura slot.
    pub aura_repeat_ms: [u32; 3],
    /// Buff mode: buff then fight, or buff/curse only.
    pub buff_mode: BuffMode,
    /// `LifeReplenishCK` / `NgaMi`: heal/buff allies below `life_rep_pct`.
    pub life_rep_enabled: bool,
    /// `LifeReplenishEdit`: ally HP percent threshold.
    pub life_rep_pct: i32,
    /// Skill ID used to heal/buff low-HP allies (`0` = auto-detect Nga My heal 93).
    pub life_rep_skill: u16,
    pub pickup: PickupFilter,
    pub return_to_anchor: bool,
    pub auto_portal: bool,
}

impl AutoConfig {
    /// Safe default configuration used on first launch and Reset Auto (#675):
    /// all silver-spending, item-selling, or risky auto-exit toggles are OFF.
    pub fn safe_default() -> Self {
        Self::default()
    }
}

impl Default for AutoConfig {
    fn default() -> Self {
        Self {
            radius: 750.0,
            hp_pct: 65,
            mp_pct: 40,
            auto_buff: true,
            support_skills: [0; 3],
            support_repeat_ms: [24_000; 3],
            aura_skills: [0; 3],
            aura_repeat_ms: [10_000; 3],
            buff_mode: BuffMode::BuffThenFight,
            life_rep_enabled: false,
            life_rep_pct: 75,
            life_rep_skill: 0,
            pickup: PickupFilter::All,
            return_to_anchor: true,
            auto_portal: false,
        }
    }
}

/// Ephemeral runtime state of Auto-Play (not persisted).
#[derive(Clone, Debug, Default)]
pub struct AutoState {
    pub enabled: bool,
    pub anchor: Option<[f32; 2]>,
    pub potion_cd: f32,
    pub buff_cd: f32,
    pub support_cds: [f32; 3],
    pub aura_cds: [f32; 3],
    pub aura_step: u8,
    pub heal_cd: f32,
    pub pickup_cd: f32,
    pub stuck_target: Option<u32>,
    pub stuck_hp: i32,
    pub stuck_t: f32,
    pub blacklist: HashMap<u32, f32>,
    pub warned_safe_zone: bool,
}

impl AutoState {
    /// Reset transient tracking when toggling Auto or changing maps.
    pub fn reset_tracking(&mut self) {
        self.warned_safe_zone = false;
        self.stuck_target = None;
        self.stuck_t = 0.0;
        self.blacklist.clear();
        self.aura_step = 0;
    }

    /// Toggle Auto on/off, anchoring at `pos` when enabling.
    pub fn toggle(&mut self, pos: [f32; 2]) -> bool {
        self.enabled = !self.enabled;
        self.reset_tracking();
        if self.enabled {
            self.anchor = Some(pos);
        }
        self.enabled
    }

    /// Set a new anchor (e.g. after map warp) and clear stale stuck/blacklist entries.
    pub fn set_anchor(&mut self, pos: [f32; 2]) {
        self.anchor = Some(pos);
        self.blacklist.clear();
        self.stuck_target = None;
        self.stuck_t = 0.0;
    }
}

/// Pre-filtered skill candidate eligible for periodic auto-buffing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BuffCandidate {
    pub id: u16,
    pub is_aura: bool,
    pub is_physical: bool,
    /// Remaining active duration in seconds (0.0 if inactive / unknown).
    pub remaining_secs: f32,
}

/// Party member (or self) considered for `LifeRep` healing/buffing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AutoAlly {
    pub id: u32,
    pub pos: [f32; 2],
    pub hp: i32,
    pub hp_max: i32,
    pub is_self: bool,
}

/// Combat skill candidate evaluated in priority order (right-click, quickbar, left-click).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CombatCandidate {
    pub id: u16,
    pub usable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AutoPlayer {
    pub pos: [f32; 2],
    pub hp: i32,
    pub hp_max: i32,
    pub mp: i32,
    pub mp_max: i32,
    pub fight_state: u8,
    /// `[hp, mp, dual]` quick potion counts.
    pub potions: [i32; 3],
    pub is_jumping: bool,
    pub attack_cd: f32,
    pub attack_target: Option<u32>,
    pub pickup_target: Option<u32>,
    pub has_move_target: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AutoNpc {
    pub id: u32,
    pub pos: [f32; 2],
    pub hp: i32,
    pub hp_max: i32,
    pub alive: bool,
    pub is_monster: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AutoDrop {
    pub id: u32,
    pub pos: [f32; 2],
    pub is_money: bool,
    pub quality: u8,
}

pub struct AutoInput<'a> {
    pub dt: f32,
    pub config: &'a AutoConfig,
    pub player: &'a AutoPlayer,
    pub buff_skills: &'a [BuffCandidate],
    pub combat_candidates: &'a [CombatCandidate],
    pub basic_skill: u16,
    pub npcs: &'a [AutoNpc],
    pub drops: &'a [AutoDrop],
    pub allies: &'a [AutoAlly],
}

/// One decision step emitted by [`tick`]. Callers translate these into existing player commands.
#[derive(Clone, Debug, PartialEq)]
pub enum AutoAction {
    UsePortal,
    /// `1` = HP potion, `2` = MP potion, `3` = dual (HP+MP) potion.
    UsePotion(u8),
    CastBuff {
        skill_id: u16,
        is_aura: bool,
        is_physical: bool,
    },
    HealAlly {
        target_id: u32,
        skill_id: u16,
    },
    PickDrop(u32),
    ClearTarget,
    Attack {
        target_id: u32,
        skill_id: u16,
    },
    MoveToAnchor([f32; 2]),
    SystemMessage(&'static str),
}

fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    (dx * dx + dy * dy).sqrt()
}

/// Pick the first usable combat skill in priority order, falling back to `basic_skill`.
pub fn pick_combat_skill(candidates: &[CombatCandidate], basic_skill: u16) -> u16 {
    for c in candidates {
        if c.usable {
            return c.id;
        }
    }
    basic_skill
}

/// Advance Auto-Play timers and return the ordered list of actions to execute this tick.
///
/// Mirrors the exact decision sequence previously inside `bins/client/src/p0_ui.rs::tick_auto_play`.
pub fn tick(state: &mut AutoState, input: &AutoInput<'_>) -> Vec<AutoAction> {
    if !state.enabled {
        return Vec::new();
    }
    let dt = input.dt.min(0.1).max(0.0);
    state.potion_cd = (state.potion_cd - dt).max(0.0);
    state.buff_cd = (state.buff_cd - dt).max(0.0);
    for cd in &mut state.support_cds {
        *cd = (*cd - dt).max(0.0);
    }
    for cd in &mut state.aura_cds {
        *cd = (*cd - dt).max(0.0);
    }
    state.heal_cd = (state.heal_cd - dt).max(0.0);
    state.pickup_cd = (state.pickup_cd - dt).max(0.0);
    state.blacklist.retain(|_, ttl| {
        *ttl -= dt;
        *ttl > 0.0
    });

    let cfg = input.config;
    let p = input.player;
    let mut actions = Vec::new();

    // 1. ComboLife auto HP/MP potion drinker + emergency TownPortal
    let hp_pct = (p.hp * 100) / p.hp_max.max(1);
    let mp_pct = (p.mp * 100) / p.mp_max.max(1);
    if cfg.auto_portal && hp_pct > 0 && hp_pct <= 18 && p.potions[0] == 0 && p.potions[2] == 0 {
        state.enabled = false;
        actions.push(AutoAction::UsePortal);
        actions.push(AutoAction::SystemMessage(MSG_EMERGENCY_PORTAL));
        return actions;
    }
    if state.potion_cd <= 0.0 {
        if hp_pct <= 35 && p.potions[2] > 0 {
            actions.push(AutoAction::UsePotion(3));
            state.potion_cd = POTION_COOLDOWN_SECS;
        } else if hp_pct <= cfg.hp_pct && p.potions[0] > 0 {
            actions.push(AutoAction::UsePotion(1));
            state.potion_cd = POTION_COOLDOWN_SECS;
        } else if mp_pct <= cfg.mp_pct && p.potions[1] > 0 {
            actions.push(AutoAction::UsePotion(2));
            state.potion_cd = POTION_COOLDOWN_SECS;
        }
    }

    // 2. Team Heal (`LifeRep` / Nga My) + Support Buffs (`Support1..3`) + Aura Rotation (`Aura1..3`)
    if !p.is_jumping && p.attack_cd <= 0.0 {
        // 2a. Heal lowest-HP% ally below threshold if configured
        if cfg.life_rep_enabled && state.heal_cd <= 0.0 {
            let heal_id = if cfg.life_rep_skill != 0 {
                cfg.life_rep_skill
            } else {
                93 // Nga My Từ Hàng Phổ Độ fallback
            };
            let heal_ok = input.buff_skills.iter().any(|b| b.id == heal_id && !b.is_aura);
            if heal_ok {
                let target = input
                    .allies
                    .iter()
                    .filter(|a| a.hp > 0 && (a.hp * 100) / a.hp_max.max(1) <= cfg.life_rep_pct)
                    .min_by_key(|a| (a.hp * 100) / a.hp_max.max(1));
                if let Some(ally) = target {
                    actions.push(AutoAction::HealAlly {
                        target_id: ally.id,
                        skill_id: heal_id,
                    });
                    state.heal_cd = HEAL_COOLDOWN_SECS;
                }
            }
        }

        // 2b. Configured Support1..3 with independent repeat timers (skip if active duration > margin)
        if cfg.auto_buff {
            let has_support_cfg = cfg.support_skills.iter().any(|&s| s != 0);
            if has_support_cfg {
                for i in 0..3 {
                    let sid = cfg.support_skills[i];
                    if sid == 0 || state.support_cds[i] > 0.0 {
                        continue;
                    }
                    if let Some(buff) = input.buff_skills.iter().find(|b| b.id == sid) {
                        if buff.remaining_secs > BUFF_REFRESH_MARGIN_SECS {
                            continue;
                        }
                        actions.push(AutoAction::CastBuff {
                            skill_id: buff.id,
                            is_aura: buff.is_aura,
                            is_physical: buff.is_physical,
                        });
                        state.support_cds[i] = cfg.support_repeat_ms[i].max(1000) as f32 / 1000.0;
                        break;
                    }
                }
            } else if state.buff_cd <= 0.0 {
                if let Some(buff) = input
                    .buff_skills
                    .iter()
                    .find(|b| !b.is_aura && b.remaining_secs <= BUFF_REFRESH_MARGIN_SECS)
                    .or_else(|| input.buff_skills.first())
                {
                    if buff.remaining_secs <= BUFF_REFRESH_MARGIN_SECS {
                        actions.push(AutoAction::CastBuff {
                            skill_id: buff.id,
                            is_aura: buff.is_aura,
                            is_physical: buff.is_physical,
                        });
                        state.buff_cd = BUFF_COOLDOWN_SECS;
                    }
                }
            }

            // 2c. Aura1..3 rotation with independent repeat timers
            for offset in 0..3 {
                let idx = (state.aura_step as usize + offset) % 3;
                let sid = cfg.aura_skills[idx];
                if sid == 0 || state.aura_cds[idx] > 0.0 {
                    continue;
                }
                if let Some(aura) = input.buff_skills.iter().find(|b| b.id == sid) {
                    actions.push(AutoAction::CastBuff {
                        skill_id: aura.id,
                        is_aura: true,
                        is_physical: aura.is_physical,
                    });
                    state.aura_cds[idx] = cfg.aura_repeat_ms[idx].max(1000) as f32 / 1000.0;
                    state.aura_step = ((idx + 1) % 3) as u8;
                    break;
                }
            }
        }
    }

    // 3. Auto-Pickup nearby drops (All / GoldAndMoney)
    if cfg.pickup != PickupFilter::Off && p.pickup_target.is_none() && state.pickup_cd <= 0.0 {
        let anchor = state.anchor.unwrap_or(p.pos);
        let max_anchor_dist = cfg.radius.max(PICKUP_MIN_ANCHOR_RADIUS);
        let best_drop = input
            .drops
            .iter()
            .filter_map(|drop| {
                if dist(drop.pos, anchor) > max_anchor_dist {
                    return None;
                }
                let ok = match cfg.pickup {
                    PickupFilter::All => true,
                    PickupFilter::GoldAndMoney => drop.is_money || drop.quality >= 1,
                    PickupFilter::Off => false,
                };
                ok.then_some((drop.id, dist(drop.pos, p.pos)))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((did, d_player)) = best_drop {
            if d_player <= PICKUP_MAX_PLAYER_DIST {
                actions.push(AutoAction::PickDrop(did));
                state.pickup_cd = PICKUP_COOLDOWN_SECS;
                return actions;
            }
        }
    }
    if p.pickup_target.is_some() {
        return actions;
    }

    // BuffOnly mode: skip combat & anchor movement
    if cfg.buff_mode == BuffMode::BuffOnly {
        return actions;
    }

    // 4. Safe-zone check
    if p.fight_state == 0 {
        if !state.warned_safe_zone {
            state.warned_safe_zone = true;
            actions.push(AutoAction::SystemMessage(MSG_SAFE_ZONE));
        }
        return actions;
    }
    state.warned_safe_zone = false;

    // 5. Anti-stuck monitor (QuaiKet: blacklist for 12s if HP unchanged for 4.0s and > 10% HP)
    let mut cur_target = p.attack_target;
    if let Some(cur_id) = cur_target {
        if let Some(npc) = input
            .npcs
            .iter()
            .find(|n| n.id == cur_id && n.is_monster && n.alive)
        {
            if state.stuck_target == Some(cur_id) && npc.hp == state.stuck_hp {
                state.stuck_t += dt;
                let mob_hp_pct = (npc.hp * 100) / npc.hp_max.max(1);
                if state.stuck_t >= STUCK_TIMEOUT_SECS && mob_hp_pct > 10 {
                    state.blacklist.insert(cur_id, BLACKLIST_TTL_SECS);
                    actions.push(AutoAction::ClearTarget);
                    cur_target = None;
                    state.stuck_target = None;
                    state.stuck_t = 0.0;
                }
            } else {
                state.stuck_target = Some(cur_id);
                state.stuck_hp = npc.hp;
                state.stuck_t = 0.0;
            }
        } else {
            actions.push(AutoAction::ClearTarget);
            cur_target = None;
            state.stuck_target = None;
            state.stuck_t = 0.0;
        }
    }

    // 6 & 7. Acquire nearest alive monster within anchor radius (prioritizing <= 20% HP), or return to anchor
    let anchor = *state.anchor.get_or_insert(p.pos);
    if cur_target.is_none() {
        let next_mob = input
            .npcs
            .iter()
            .filter(|n| {
                n.is_monster
                    && n.alive
                    && !state.blacklist.contains_key(&n.id)
                    && dist(n.pos, anchor) <= cfg.radius
            })
            .min_by(|a, b| {
                let a_low = (a.hp * 100) / a.hp_max.max(1) <= 20;
                let b_low = (b.hp * 100) / b.hp_max.max(1) <= 20;
                b_low
                    .cmp(&a_low)
                    .then_with(|| dist(a.pos, p.pos).total_cmp(&dist(b.pos, p.pos)))
            })
            .map(|n| n.id);

        if let Some(nid) = next_mob {
            let skill_id = pick_combat_skill(input.combat_candidates, input.basic_skill);
            actions.push(AutoAction::Attack {
                target_id: nid,
                skill_id,
            });
        } else if cfg.return_to_anchor && dist(p.pos, anchor) > ANCHOR_RETURN_DIST && !p.has_move_target {
            actions.push(AutoAction::MoveToAnchor(anchor));
        }
    }

    actions
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player() -> AutoPlayer {
        AutoPlayer {
            pos: [0.0, 0.0],
            hp: 100,
            hp_max: 100,
            mp: 100,
            mp_max: 100,
            fight_state: 1,
            potions: [5, 5, 5],
            is_jumping: false,
            attack_cd: 0.0,
            attack_target: None,
            pickup_target: None,
            has_move_target: false,
        }
    }

    fn state_on() -> AutoState {
        let mut s = AutoState::default();
        s.toggle([0.0, 0.0]);
        s
    }

    fn input<'a>(
        cfg: &'a AutoConfig,
        p: &'a AutoPlayer,
        npcs: &'a [AutoNpc],
        drops: &'a [AutoDrop],
        buffs: &'a [BuffCandidate],
    ) -> AutoInput<'a> {
        AutoInput {
            dt: 0.05,
            config: cfg,
            player: p,
            buff_skills: buffs,
            combat_candidates: &[],
            basic_skill: 53,
            npcs,
            drops,
            allies: &[],
        }
    }

    #[test]
    fn config_serde_round_trips_and_defaults_missing_fields() {
        let cfg = AutoConfig {
            radius: 900.0,
            hp_pct: 55,
            mp_pct: 30,
            auto_buff: false,
            support_skills: [100, 101, 0],
            support_repeat_ms: [15_000, 30_000, 24_000],
            aura_skills: [200, 201, 0],
            aura_repeat_ms: [5_000, 8_000, 10_000],
            buff_mode: BuffMode::BuffOnly,
            life_rep_enabled: true,
            life_rep_pct: 70,
            life_rep_skill: 93,
            pickup: PickupFilter::GoldAndMoney,
            return_to_anchor: false,
            auto_portal: true,
        };
        let json = serde_json::to_string(&cfg).unwrap();
        let back: AutoConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back, cfg);

        let partial: AutoConfig = serde_json::from_str(r#"{"hp_pct": 80}"#).unwrap();
        assert_eq!(partial.hp_pct, 80);
        assert_eq!(partial.radius, AutoConfig::default().radius);
        assert_eq!(partial.pickup, PickupFilter::All);
        assert_eq!(partial.buff_mode, BuffMode::BuffThenFight);
        assert!(!partial.life_rep_enabled);
    }

    #[test]
    fn drinks_potions_with_dual_priority_cooldown_and_emergency_portal() {
        let mut cfg = AutoConfig::default();
        cfg.auto_portal = true;
        let mut st = state_on();

        // Emergency portal when HP <= 18% and both HP & dual potions are empty
        let mut p = player();
        p.hp = 15;
        p.potions = [0, 5, 0];
        let acts = tick(&mut st, &input(&cfg, &p, &[], &[], &[]));
        assert!(!st.enabled);
        assert_eq!(
            acts,
            vec![
                AutoAction::UsePortal,
                AutoAction::SystemMessage(MSG_EMERGENCY_PORTAL)
            ]
        );

        // Dual potion (3) takes priority when HP <= 35%
        let mut st = state_on();
        p.hp = 30;
        p.potions = [5, 5, 2];
        assert_eq!(tick(&mut st, &input(&cfg, &p, &[], &[], &[])), vec![AutoAction::UsePotion(3)]);
        assert!(st.potion_cd > 0.0);
        // Cooldown blocks drinking again immediately
        assert!(tick(&mut st, &input(&cfg, &p, &[], &[], &[])).is_empty());

        // HP potion (1) when dual is empty and HP <= hp_pct
        let mut st = state_on();
        p.hp = 60;
        p.potions = [5, 5, 0];
        assert_eq!(tick(&mut st, &input(&cfg, &p, &[], &[], &[])), vec![AutoAction::UsePotion(1)]);

        // MP potion (2) when HP is fine and MP <= mp_pct
        let mut st = state_on();
        p.hp = 100;
        p.mp = 35;
        assert_eq!(tick(&mut st, &input(&cfg, &p, &[], &[], &[])), vec![AutoAction::UsePotion(2)]);
    }

    #[test]
    fn casts_first_buff_and_respects_cooldown_and_jumping() {
        let cfg = AutoConfig::default();
        let buffs = [
            BuffCandidate { id: 100, is_aura: false, is_physical: true, remaining_secs: 0.0 },
            BuffCandidate { id: 101, is_aura: true, is_physical: false, remaining_secs: 0.0 },
        ];
        let mut p = player();
        let mut st = state_on();

        // Jumping blocks buffing
        p.is_jumping = true;
        assert!(tick(&mut st, &input(&cfg, &p, &[], &[], &buffs)).is_empty());

        // Attack cooldown blocks buffing
        p.is_jumping = false;
        p.attack_cd = 0.2;
        assert!(tick(&mut st, &input(&cfg, &p, &[], &[], &buffs)).is_empty());

        // Casts first eligible buff and starts 24s cooldown
        p.attack_cd = 0.0;
        assert_eq!(
            tick(&mut st, &input(&cfg, &p, &[], &[], &buffs)),
            vec![AutoAction::CastBuff { skill_id: 100, is_aura: false, is_physical: true }]
        );
        assert_eq!(st.buff_cd, BUFF_COOLDOWN_SECS);
        assert!(tick(&mut st, &input(&cfg, &p, &[], &[], &buffs)).is_empty());
    }

    #[test]
    fn picks_nearest_allowed_drop_and_respects_filter_and_range() {
        let mut cfg = AutoConfig::default();
        let p = player();
        let drops = [
            AutoDrop { id: 1, pos: [100.0, 0.0], is_money: false, quality: 0 }, // white trash, nearest
            AutoDrop { id: 2, pos: [200.0, 0.0], is_money: true, quality: 0 },  // money
            AutoDrop { id: 3, pos: [600.0, 0.0], is_money: true, quality: 2 },  // too far (> 520)
        ];

        // All picks white trash (closest)
        let mut st = state_on();
        assert_eq!(tick(&mut st, &input(&cfg, &p, &[], &drops, &[])), vec![AutoAction::PickDrop(1)]);
        assert_eq!(st.pickup_cd, PICKUP_COOLDOWN_SECS);

        // GoldAndMoney skips white item and picks money
        cfg.pickup = PickupFilter::GoldAndMoney;
        let mut st = state_on();
        assert_eq!(tick(&mut st, &input(&cfg, &p, &[], &drops, &[])), vec![AutoAction::PickDrop(2)]);

        // Off ignores all drops
        cfg.pickup = PickupFilter::Off;
        let mut st = state_on();
        assert!(tick(&mut st, &input(&cfg, &p, &[], &drops, &[])).is_empty());
    }

    #[test]
    fn blacklists_stuck_monster_after_4s_unless_hp_le_10_pct() {
        let cfg = AutoConfig::default();
        let mut st = state_on();
        let mut p = player();
        p.attack_target = Some(42);
        let healthy_mob = [AutoNpc {
            id: 42,
            pos: [100.0, 0.0],
            hp: 50,
            hp_max: 100,
            alive: true,
            is_monster: true,
        }];
        let mut inp = input(&cfg, &p, &healthy_mob, &[], &[]);
        inp.dt = 0.0625;

        // First tick records stuck_target/stuck_hp
        assert!(tick(&mut st, &inp).is_empty());
        assert_eq!(st.stuck_target, Some(42));
        // 63 more ticks = 3.9375s (not yet blacklisted)
        for _ in 0..63 {
            assert!(tick(&mut st, &inp).is_empty());
        }
        // 64th tick = 4.0s exact -> blacklisted for 12s and target cleared
        assert_eq!(tick(&mut st, &inp), vec![AutoAction::ClearTarget]);
        assert!(st.blacklist.contains_key(&42));
        assert!((st.blacklist[&42] - BLACKLIST_TTL_SECS).abs() < 0.01);

        // Monster at <= 10% HP is never blacklisted even after 5s
        let mut st2 = state_on();
        let dying_mob = [AutoNpc {
            id: 99,
            pos: [100.0, 0.0],
            hp: 10,
            hp_max: 100,
            alive: true,
            is_monster: true,
        }];
        p.attack_target = Some(99);
        let mut inp2 = input(&cfg, &p, &dying_mob, &[], &[]);
        inp2.dt = 0.1;
        for _ in 0..60 {
            assert!(tick(&mut st2, &inp2).is_empty());
        }
        assert!(!st2.blacklist.contains_key(&99));
    }

    #[test]
    fn selects_low_hp_monster_first_ignores_blacklist_and_uses_combat_skill_priority() {
        let cfg = AutoConfig::default();
        let mut st = state_on();
        st.blacklist.insert(1, 10.0);
        let p = player();
        let npcs = [
            AutoNpc { id: 1, pos: [10.0, 0.0], hp: 10, hp_max: 100, alive: true, is_monster: true },  // blacklisted
            AutoNpc { id: 2, pos: [100.0, 0.0], hp: 100, hp_max: 100, alive: true, is_monster: true }, // nearer but full HP
            AutoNpc { id: 3, pos: [250.0, 0.0], hp: 20, hp_max: 100, alive: true, is_monster: true },  // <= 20% HP priority
            AutoNpc { id: 4, pos: [900.0, 0.0], hp: 5, hp_max: 100, alive: true, is_monster: true },   // outside radius
            AutoNpc { id: 5, pos: [50.0, 0.0], hp: 10, hp_max: 100, alive: true, is_monster: false },  // non-monster
        ];
        let inp = AutoInput {
            dt: 0.05,
            config: &cfg,
            player: &p,
            buff_skills: &[],
            combat_candidates: &[
                CombatCandidate { id: 300, usable: false },
                CombatCandidate { id: 301, usable: true },
            ],
            basic_skill: 53,
            npcs: &npcs,
            drops: &[],
            allies: &[],
        };
        assert_eq!(
            tick(&mut st, &inp),
            vec![AutoAction::Attack { target_id: 3, skill_id: 301 }]
        );
    }

    #[test]
    fn returns_to_anchor_when_no_monster_and_warns_once_in_safe_zone() {
        let mut cfg = AutoConfig::default();
        let mut st = state_on(); // anchored at [0, 0]
        let mut p = player();
        p.pos = [250.0, 0.0]; // > 180 from anchor

        // Returns to anchor when enabled and idle
        assert_eq!(tick(&mut st, &input(&cfg, &p, &[], &[], &[])), vec![AutoAction::MoveToAnchor([0.0, 0.0])]);

        // Does not override an existing move target
        p.has_move_target = true;
        assert!(tick(&mut st, &input(&cfg, &p, &[], &[], &[])).is_empty());

        // Disabled flag skips returning
        p.has_move_target = false;
        cfg.return_to_anchor = false;
        assert!(tick(&mut st, &input(&cfg, &p, &[], &[], &[])).is_empty());

        // Safe zone warns once and resets after leaving safe zone
        p.fight_state = 0;
        assert_eq!(tick(&mut st, &input(&cfg, &p, &[], &[], &[])), vec![AutoAction::SystemMessage(MSG_SAFE_ZONE)]);
        assert!(tick(&mut st, &input(&cfg, &p, &[], &[], &[])).is_empty());
        p.fight_state = 1;
        let _ = tick(&mut st, &input(&cfg, &p, &[], &[], &[]));
        assert!(!st.warned_safe_zone);
    }

    #[test]
    fn support_and_aura_repeat_timers_skip_active_and_rotate() {
        let mut cfg = AutoConfig::default();
        cfg.support_skills = [100, 101, 0];
        cfg.support_repeat_ms = [10_000, 5_000, 24_000];
        cfg.aura_skills = [200, 201, 0];
        cfg.aura_repeat_ms = [2_000, 2_000, 10_000];
        cfg.buff_mode = BuffMode::BuffOnly;

        let mut st = state_on();
        let p = player();
        let buffs = [
            BuffCandidate { id: 100, is_aura: false, is_physical: false, remaining_secs: 15.0 }, // still active -> skipped!
            BuffCandidate { id: 101, is_aura: false, is_physical: true, remaining_secs: 1.0 },   // expiring -> cast!
            BuffCandidate { id: 200, is_aura: true, is_physical: false, remaining_secs: 0.0 },
            BuffCandidate { id: 201, is_aura: true, is_physical: false, remaining_secs: 0.0 },
        ];
        let mob = [AutoNpc {
            id: 9,
            pos: [50.0, 0.0],
            hp: 100,
            hp_max: 100,
            alive: true,
            is_monster: true,
        }];

        // First tick: skips 100 (15s left), casts 101 and aura 200; BuffOnly skips attacking mob #9
        let acts = tick(&mut st, &input(&cfg, &p, &mob, &[], &buffs));
        assert_eq!(
            acts,
            vec![
                AutoAction::CastBuff { skill_id: 101, is_aura: false, is_physical: true },
                AutoAction::CastBuff { skill_id: 200, is_aura: true, is_physical: false },
            ]
        );
        assert_eq!(st.aura_step, 1);

        // Next tick: rotates to aura 201 (independent aura timer)
        let acts2 = tick(&mut st, &input(&cfg, &p, &mob, &[], &buffs));
        assert_eq!(
            acts2,
            vec![AutoAction::CastBuff { skill_id: 201, is_aura: true, is_physical: false }]
        );
        assert_eq!(st.aura_step, 2);
    }

    #[test]
    fn life_rep_heals_lowest_hp_ally_below_threshold() {
        let mut cfg = AutoConfig::default();
        cfg.auto_buff = false;
        cfg.life_rep_enabled = true;
        cfg.life_rep_pct = 75;
        cfg.life_rep_skill = 93;

        let mut st = state_on();
        let p = player();
        let buffs = [BuffCandidate { id: 93, is_aura: false, is_physical: false, remaining_secs: 0.0 }];
        let allies = [
            AutoAlly { id: 1, pos: [0.0, 0.0], hp: 80, hp_max: 100, is_self: true },   // 80% > 75%
            AutoAlly { id: 2, pos: [50.0, 0.0], hp: 60, hp_max: 100, is_self: false }, // 60%
            AutoAlly { id: 3, pos: [80.0, 0.0], hp: 30, hp_max: 100, is_self: false }, // 30% lowest!
        ];
        let inp = AutoInput {
            dt: 0.05,
            config: &cfg,
            player: &p,
            buff_skills: &buffs,
            combat_candidates: &[],
            basic_skill: 53,
            npcs: &[],
            drops: &[],
            allies: &allies,
        };
        assert_eq!(
            tick(&mut st, &inp),
            vec![AutoAction::HealAlly { target_id: 3, skill_id: 93 }]
        );
        // Cooldown prevents spamming heal immediately
        assert!(tick(&mut st, &inp).is_empty());
    }
}
