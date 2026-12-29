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

/// Serializable Auto-Play settings shared between client and simbot (`#635`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoConfig {
    pub radius: f32,
    // --- Combat (Tab 3: Chiến đấu, VLOFFLINE `UiAutoPlay.ini`) ---
    /// `KillNpcCK`: automatically acquire and attack monsters.
    pub kill_npc: bool,
    /// `FightNearCK`: prioritize monsters within `fight_near_dist` of player.
    pub fight_near: bool,
    /// `FightNearEdit`: close-range priority radius (px).
    pub fight_near_dist: f32,
    /// `DistanceEdit`: desired keep-distance (kiting) from target (0 = disabled).
    pub keep_distance: f32,
    /// `FollowTargetCK`: chase targets beyond immediate proximity.
    pub follow_target: bool,
    /// `QuanhDiemCK` / `AnchorRadius`: center target search on `anchor` instead of player position.
    pub anchor_radius_enabled: bool,
    /// `OverTargetCK`: skip monsters already being attacked by another player.
    pub over_target: bool,
    /// `VTCombat`: up to 5 combat skill IDs tried in rotation order (`0` = unused).
    pub combat_skills: [u16; 5],
    /// Opening skill cast once per fresh target (`0` = unused).
    pub opener_skill: u16,
    /// Preferred skill when attacking a boss (`0` = unused).
    pub boss_skill: u16,
    // --- Other tabs ---
    pub hp_pct: i32,
    pub mp_pct: i32,
    pub auto_buff: bool,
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
            kill_npc: true,
            fight_near: false,
            fight_near_dist: 220.0,
            keep_distance: 0.0,
            follow_target: true,
            anchor_radius_enabled: true,
            over_target: false,
            combat_skills: [0; 5],
            opener_skill: 0,
            boss_skill: 0,
            hp_pct: 65,
            mp_pct: 40,
            auto_buff: true,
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
    pub pickup_cd: f32,
    pub stuck_target: Option<u32>,
    pub stuck_hp: i32,
    pub stuck_t: f32,
    pub blacklist: HashMap<u32, f32>,
    pub warned_safe_zone: bool,
    pub combat_step: u8,
    pub opener_used_for: Option<u32>,
}

impl AutoState {
    /// Reset transient tracking when toggling Auto or changing maps.
    pub fn reset_tracking(&mut self) {
        self.warned_safe_zone = false;
        self.stuck_target = None;
        self.stuck_t = 0.0;
        self.blacklist.clear();
        self.combat_step = 0;
        self.opener_used_for = None;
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuffCandidate {
    pub id: u16,
    pub is_aura: bool,
    pub is_physical: bool,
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
    pub is_boss: bool,
    pub is_contested: bool,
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
    PickDrop(u32),
    ClearTarget,
    Attack {
        target_id: u32,
        skill_id: u16,
    },
    MoveAway([f32; 2]),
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

/// Select the combat skill for `target` respecting boss skill, opener skill,
/// 5-slot rotation (`VTCombat`), weapon/horse usability, and basic-skill fallback.
pub fn pick_combat_skill_for_target(
    state: &mut AutoState,
    cfg: &AutoConfig,
    target: &AutoNpc,
    candidates: &[CombatCandidate],
    basic_skill: u16,
) -> u16 {
    let is_usable = |sid: u16| -> bool {
        if sid == 0 {
            return false;
        }
        candidates
            .iter()
            .find(|c| c.id == sid)
            .map(|c| c.usable)
            .unwrap_or(false)
    };

    if target.is_boss && is_usable(cfg.boss_skill) {
        return cfg.boss_skill;
    }
    if cfg.opener_skill != 0
        && state.opener_used_for != Some(target.id)
        && is_usable(cfg.opener_skill)
    {
        state.opener_used_for = Some(target.id);
        return cfg.opener_skill;
    }
    for offset in 0..5 {
        let idx = (state.combat_step as usize + offset) % 5;
        let sid = cfg.combat_skills[idx];
        if is_usable(sid) {
            state.combat_step = ((idx + 1) % 5) as u8;
            return sid;
        }
    }
    pick_combat_skill(candidates, basic_skill)
}

fn step_away_from(player_pos: [f32; 2], mob_pos: [f32; 2], step: f32) -> [f32; 2] {
    let dx = player_pos[0] - mob_pos[0];
    let dy = player_pos[1] - mob_pos[1];
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1.0 {
        [player_pos[0] - step, player_pos[1]]
    } else {
        [player_pos[0] + dx / len * step, player_pos[1] + dy / len * step]
    }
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

    // 2. Periodic Auto-Buff (caller filters by HorseLimit & EqtLimit)
    if cfg.auto_buff && state.buff_cd <= 0.0 && !p.is_jumping && p.attack_cd <= 0.0 {
        if let Some(buff) = input.buff_skills.first() {
            actions.push(AutoAction::CastBuff {
                skill_id: buff.id,
                is_aura: buff.is_aura,
                is_physical: buff.is_physical,
            });
            state.buff_cd = BUFF_COOLDOWN_SECS;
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

    // 4. Safe-zone check
    if p.fight_state == 0 {
        if !state.warned_safe_zone {
            state.warned_safe_zone = true;
            actions.push(AutoAction::SystemMessage(MSG_SAFE_ZONE));
        }
        return actions;
    }
    state.warned_safe_zone = false;

    // 5. Anti-stuck monitor (QuaiKet: step away & blacklist for 12s if HP unchanged for 4.0s and > 10% HP)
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
                    actions.push(AutoAction::MoveAway(step_away_from(p.pos, npc.pos, 120.0)));
                    cur_target = None;
                    state.stuck_target = None;
                    state.stuck_t = 0.0;
                    state.opener_used_for = None;
                }
            } else {
                state.stuck_target = Some(cur_id);
                state.stuck_hp = npc.hp;
                state.stuck_t = 0.0;
            }
            // Optional keep-distance spacing (kiting) for ranged sects
            if cur_target.is_some()
                && cfg.keep_distance > 0.0
                && !p.has_move_target
                && dist(p.pos, npc.pos) < cfg.keep_distance
            {
                let target_dist = (cfg.keep_distance - dist(p.pos, npc.pos)).max(60.0);
                actions.push(AutoAction::MoveAway(step_away_from(p.pos, npc.pos, target_dist)));
            }
        } else {
            actions.push(AutoAction::ClearTarget);
            cur_target = None;
            state.stuck_target = None;
            state.stuck_t = 0.0;
            state.opener_used_for = None;
        }
    }

    // 6 & 7. Acquire best alive monster within search radius, or return to anchor
    let anchor = *state.anchor.get_or_insert(p.pos);
    let search_center = if cfg.anchor_radius_enabled { anchor } else { p.pos };
    if cur_target.is_none() {
        let next_mob = if cfg.kill_npc {
            input
                .npcs
                .iter()
                .filter(|n| {
                    n.is_monster
                        && n.alive
                        && !state.blacklist.contains_key(&n.id)
                        && !(cfg.over_target && n.is_contested)
                        && dist(n.pos, search_center) <= cfg.radius
                        && (cfg.follow_target || dist(n.pos, p.pos) <= cfg.radius)
                })
                .min_by(|a, b| {
                    let a_low = (a.hp * 100) / a.hp_max.max(1) <= 20;
                    let b_low = (b.hp * 100) / b.hp_max.max(1) <= 20;
                    let a_near = cfg.fight_near && dist(a.pos, p.pos) <= cfg.fight_near_dist;
                    let b_near = cfg.fight_near && dist(b.pos, p.pos) <= cfg.fight_near_dist;
                    b_low
                        .cmp(&a_low)
                        .then_with(|| b_near.cmp(&a_near))
                        .then_with(|| dist(a.pos, p.pos).total_cmp(&dist(b.pos, p.pos)))
                })
        } else {
            None
        };

        if let Some(mob) = next_mob {
            let skill_id = pick_combat_skill_for_target(
                state,
                cfg,
                mob,
                input.combat_candidates,
                input.basic_skill,
            );
            actions.push(AutoAction::Attack {
                target_id: mob.id,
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
        }
    }

    #[test]
    fn config_serde_round_trips_and_defaults_missing_fields() {
        let cfg = AutoConfig {
            radius: 900.0,
            kill_npc: true,
            fight_near: true,
            fight_near_dist: 260.0,
            keep_distance: 180.0,
            follow_target: false,
            anchor_radius_enabled: false,
            over_target: true,
            combat_skills: [101, 102, 103, 0, 0],
            opener_skill: 201,
            boss_skill: 301,
            hp_pct: 55,
            mp_pct: 30,
            auto_buff: false,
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
        assert!(partial.kill_npc);
        assert!(!partial.over_target);
        assert_eq!(partial.combat_skills, [0; 5]);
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
            BuffCandidate { id: 100, is_aura: false, is_physical: true },
            BuffCandidate { id: 101, is_aura: true, is_physical: false },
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
            is_boss: false,
            is_contested: false,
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
        // 64th tick = 4.0s exact -> clears target, steps away, and blacklists for 12s
        let acts = tick(&mut st, &inp);
        assert_eq!(acts[0], AutoAction::ClearTarget);
        assert!(matches!(acts.get(1), Some(AutoAction::MoveAway(pos)) if pos[0] < 0.0));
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
            is_boss: false,
            is_contested: false,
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
            AutoNpc { id: 1, pos: [10.0, 0.0], hp: 10, hp_max: 100, alive: true, is_monster: true, is_boss: false, is_contested: false },  // blacklisted
            AutoNpc { id: 2, pos: [100.0, 0.0], hp: 100, hp_max: 100, alive: true, is_monster: true, is_boss: false, is_contested: false }, // nearer but full HP
            AutoNpc { id: 3, pos: [250.0, 0.0], hp: 20, hp_max: 100, alive: true, is_monster: true, is_boss: false, is_contested: false },  // <= 20% HP priority
            AutoNpc { id: 4, pos: [900.0, 0.0], hp: 5, hp_max: 100, alive: true, is_monster: true, is_boss: false, is_contested: false },   // outside radius
            AutoNpc { id: 5, pos: [50.0, 0.0], hp: 10, hp_max: 100, alive: true, is_monster: false, is_boss: false, is_contested: false },  // non-monster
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
    fn over_target_skips_contested_and_skill_rotation_supports_opener_and_boss() {
        let mut cfg = AutoConfig::default();
        cfg.over_target = true;
        cfg.opener_skill = 200;
        cfg.boss_skill = 300;
        cfg.combat_skills = [101, 102, 0, 104, 0];

        let mut st = state_on();
        let p = player();
        let contested = AutoNpc {
            id: 1,
            pos: [50.0, 0.0],
            hp: 10,
            hp_max: 100,
            alive: true,
            is_monster: true,
            is_boss: false,
            is_contested: true,
        };
        let free_mob = AutoNpc {
            id: 2,
            pos: [150.0, 0.0],
            hp: 100,
            hp_max: 100,
            alive: true,
            is_monster: true,
            is_boss: false,
            is_contested: false,
        };
        let boss_mob = AutoNpc {
            id: 3,
            pos: [200.0, 0.0],
            hp: 1000,
            hp_max: 1000,
            alive: true,
            is_monster: true,
            is_boss: true,
            is_contested: false,
        };
        let candidates = [
            CombatCandidate { id: 200, usable: true },
            CombatCandidate { id: 300, usable: true },
            CombatCandidate { id: 101, usable: true },
            CombatCandidate { id: 102, usable: false }, // unusable (weapon/horse) -> skipped
            CombatCandidate { id: 104, usable: true },
        ];

        // OverTargetCK skips contested low-HP mob #1 and hits #2 with opener skill 200
        let inp = AutoInput {
            dt: 0.05,
            config: &cfg,
            player: &p,
            buff_skills: &[],
            combat_candidates: &candidates,
            basic_skill: 53,
            npcs: &[contested, free_mob],
            drops: &[],
        };
        assert_eq!(
            tick(&mut st, &inp),
            vec![AutoAction::Attack { target_id: 2, skill_id: 200 }]
        );

        // Next attacks on same target #2 cycle usable combat_skills: 101 -> 104 (skipping unusable 102)
        assert_eq!(pick_combat_skill_for_target(&mut st, &cfg, &free_mob, &candidates, 53), 101);
        assert_eq!(pick_combat_skill_for_target(&mut st, &cfg, &free_mob, &candidates, 53), 104);

        // Boss target uses boss_skill 300 directly
        assert_eq!(pick_combat_skill_for_target(&mut st, &cfg, &boss_mob, &candidates, 53), 300);
    }

    #[test]
    fn keep_distance_moves_away_and_anchor_radius_flag_switches_center() {
        let mut cfg = AutoConfig::default();
        cfg.keep_distance = 200.0;
        let mut st = state_on(); // anchor at [0, 0]
        let mut p = player();
        p.attack_target = Some(10);
        let close_mob = AutoNpc {
            id: 10,
            pos: [50.0, 0.0],
            hp: 100,
            hp_max: 100,
            alive: true,
            is_monster: true,
            is_boss: false,
            is_contested: false,
        };
        let acts = tick(&mut st, &input(&cfg, &p, &[close_mob], &[], &[]));
        assert!(matches!(acts.as_slice(), [AutoAction::MoveAway(pos)] if pos[0] < 0.0));

        // Disabling anchor_radius centers search on player position instead of anchor [0, 0]
        cfg.anchor_radius_enabled = false;
        cfg.radius = 200.0;
        p.attack_target = None;
        p.pos = [1000.0, 0.0];
        let far_mob = AutoNpc {
            id: 20,
            pos: [1100.0, 0.0],
            hp: 100,
            hp_max: 100,
            alive: true,
            is_monster: true,
            is_boss: false,
            is_contested: false,
        };
        assert_eq!(
            tick(&mut st, &input(&cfg, &p, &[far_mob], &[], &[])),
            vec![AutoAction::Attack { target_id: 20, skill_id: 53 }]
        );
    }
}
