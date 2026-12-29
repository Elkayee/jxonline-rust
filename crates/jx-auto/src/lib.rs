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
pub const PICKUP_NEAR_DIST: f32 = 160.0;
pub const PICKUP_MIN_ANCHOR_RADIUS: f32 = 550.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PickKind {
    #[default]
    All,
    MagicOrBetter,
    GoldOnly,
}

impl PickKind {
    pub fn next(self) -> Self {
        match self {
            Self::All => Self::MagicOrBetter,
            Self::MagicOrBetter => Self::GoldOnly,
            Self::GoldOnly => Self::All,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Mọi trang bị",
            Self::MagicOrBetter => "Xanh trở lên",
            Self::GoldOnly => "Chỉ Hoàng Kim",
        }
    }
}

/// Minimum magic attribute filter rule (`FilterMagic` in VLOFFLINE `UiAutoPlay.ini`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MagicFilterRule {
    pub attrib_id: u16,
    pub min_value: i32,
}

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
    pub hp_pct: i32,
    pub mp_pct: i32,
    pub auto_buff: bool,
    pub pickup: PickupFilter,
    // --- Loot & Magic Filter (Tab 2: Nhặt đồ, VLOFFLINE `UiAutoPlay.ini`, #679) ---
    /// `PickMoneyChecker`.
    pub pick_money: bool,
    /// `PickChecker`: pick up equipment (`genre == 0`).
    pub pick_equip: bool,
    /// `PickNotEquipChecker`: pick up non-equipment items (potions/materials/etc.).
    pub pick_not_equip: bool,
    /// `PickEdit` / `PickKind`: equipment quality gate.
    pub pick_kind: PickKind,
    /// `FollowPickCK`: run toward drops up to `PICKUP_MAX_PLAYER_DIST` (else only near `PICKUP_NEAR_DIST`).
    pub follow_pick: bool,
    /// `PickFightNoneCK` / `PickFN`: allow picking up while not fighting / in safe zone.
    pub pick_fight_none: bool,
    /// `SaveJewelryCK`: keep rings/amulets/pendants from selling.
    pub save_jewelry: bool,
    /// `FilterEquipmentCK`: enable attribute filter rules.
    pub filter_equip_enabled: bool,
    /// `FilterMagic`: list of `(attrib_id, min_value)` rules (all must match).
    pub filter_magic: Vec<MagicFilterRule>,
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
            pickup: PickupFilter::All,
            pick_money: true,
            pick_equip: true,
            pick_not_equip: true,
            pick_kind: PickKind::All,
            follow_pick: true,
            pick_fight_none: false,
            save_jewelry: true,
            filter_equip_enabled: false,
            filter_magic: Vec::new(),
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
}

impl AutoState {
    /// Reset transient tracking when toggling Auto or changing maps.
    pub fn reset_tracking(&mut self) {
        self.warned_safe_zone = false;
        self.stuck_target = None;
        self.stuck_t = 0.0;
        self.blacklist.clear();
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
}

#[derive(Clone, Debug, PartialEq)]
pub struct AutoDrop {
    pub id: u32,
    pub pos: [f32; 2],
    pub is_money: bool,
    pub quality: u8,
    pub genre: u8,
    pub detail: u16,
    pub magics: Vec<(u16, i32)>,
}

/// Returns `true` for jewelry equipment (ring `3`, amulet `4`, pendant `9`).
pub fn is_jewelry(genre: u8, detail: u16) -> bool {
    genre == 0 && matches!(detail, 3 | 4 | 9)
}

/// Returns `true` if `magics` satisfies every `(attrib_id, min_value)` rule in `rules`.
pub fn matches_magic_filter(rules: &[MagicFilterRule], magics: &[(u16, i32)]) -> bool {
    rules.iter().all(|rule| {
        magics
            .iter()
            .any(|&(id, val)| id == rule.attrib_id && val >= rule.min_value)
    })
}

/// Shared predicate used by both loot pickup and sell-trash logistics (`#680`) to protect
/// Hoàng Kim items, jewelry (when `save_jewelry` is enabled), and attribute-filter matches.
pub fn should_keep_item(
    cfg: &AutoConfig,
    quality: u8,
    genre: u8,
    detail: u16,
    magics: &[(u16, i32)],
) -> bool {
    if quality >= 2 {
        return true;
    }
    if cfg.save_jewelry && is_jewelry(genre, detail) {
        return true;
    }
    if cfg.filter_equip_enabled && genre == 0 && !cfg.filter_magic.is_empty() {
        return matches_magic_filter(&cfg.filter_magic, magics);
    }
    false
}

/// Returns `true` if `drop` passes the configured loot toggles and `FilterMagic` rules.
pub fn should_pick_drop(cfg: &AutoConfig, drop: &AutoDrop) -> bool {
    if cfg.pickup == PickupFilter::Off {
        return false;
    }
    if drop.is_money {
        return cfg.pick_money;
    }
    // Always pick Hoàng Kim items regardless of attribute filters.
    if drop.quality >= 2 {
        return true;
    }
    if cfg.pickup == PickupFilter::GoldAndMoney {
        return drop.quality >= 1;
    }
    if drop.genre != 0 {
        return cfg.pick_not_equip;
    }
    if !cfg.pick_equip {
        return false;
    }
    match cfg.pick_kind {
        PickKind::All => {}
        PickKind::MagicOrBetter => {
            if drop.quality < 1 {
                return false;
            }
        }
        PickKind::GoldOnly => return false,
    }
    if cfg.filter_equip_enabled && !cfg.filter_magic.is_empty() {
        return matches_magic_filter(&cfg.filter_magic, &drop.magics);
    }
    true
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

    // 3. Auto-Pickup nearby drops (`PickMoney`, `PickEquip`, `PickNotEquip`, `PickKind`, `FilterMagic`, `FollowPick`, `PickFN`)
    let can_pick_now = p.fight_state != 0 || cfg.pick_fight_none;
    if cfg.pickup != PickupFilter::Off
        && can_pick_now
        && p.pickup_target.is_none()
        && state.pickup_cd <= 0.0
    {
        let anchor = state.anchor.unwrap_or(p.pos);
        let max_anchor_dist = cfg.radius.max(PICKUP_MIN_ANCHOR_RADIUS);
        let max_player_dist = if cfg.follow_pick {
            PICKUP_MAX_PLAYER_DIST
        } else {
            PICKUP_NEAR_DIST
        };
        let best_drop = input
            .drops
            .iter()
            .filter_map(|drop| {
                if dist(drop.pos, anchor) > max_anchor_dist {
                    return None;
                }
                should_pick_drop(cfg, drop).then_some((drop.id, dist(drop.pos, p.pos)))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((did, d_player)) = best_drop {
            if d_player <= max_player_dist {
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
        }
    }

    #[test]
    fn config_serde_round_trips_and_defaults_missing_fields() {
        let cfg = AutoConfig {
            radius: 900.0,
            hp_pct: 55,
            mp_pct: 30,
            auto_buff: false,
            pickup: PickupFilter::GoldAndMoney,
            pick_money: true,
            pick_equip: true,
            pick_not_equip: false,
            pick_kind: PickKind::MagicOrBetter,
            follow_pick: false,
            pick_fight_none: true,
            save_jewelry: true,
            filter_equip_enabled: true,
            filter_magic: vec![MagicFilterRule { attrib_id: 85, min_value: 100 }],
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
        assert!(partial.pick_money);
        assert!(partial.save_jewelry);
        assert!(!partial.filter_equip_enabled);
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
            AutoDrop { id: 1, pos: [100.0, 0.0], is_money: false, quality: 0, genre: 0, detail: 0, magics: vec![] }, // white trash, nearest
            AutoDrop { id: 2, pos: [200.0, 0.0], is_money: true, quality: 0, genre: 0, detail: 0, magics: vec![] },  // money
            AutoDrop { id: 3, pos: [600.0, 0.0], is_money: true, quality: 2, genre: 0, detail: 0, magics: vec![] },  // too far (> 520)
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
    fn filter_magic_matches_values_multiple_rules_and_always_picks_gold() {
        let mut cfg = AutoConfig::default();
        cfg.pick_kind = PickKind::MagicOrBetter;
        cfg.filter_equip_enabled = true;
        cfg.filter_magic = vec![
            MagicFilterRule { attrib_id: 85, min_value: 100 }, // Sinh lực >= 100
            MagicFilterRule { attrib_id: 89, min_value: 50 },  // Nội lực >= 50
        ];

        // Missing value (HP only 80 < 100) -> rejected
        let low_val = AutoDrop {
            id: 1,
            pos: [50.0, 0.0],
            is_money: false,
            quality: 1,
            genre: 0,
            detail: 0,
            magics: vec![(85, 80), (89, 60)],
        };
        assert!(!should_pick_drop(&cfg, &low_val));
        assert!(!should_keep_item(&cfg, 1, 0, 0, &low_val.magics));

        // Only one of two attributes present -> rejected
        let one_attr = AutoDrop {
            id: 2,
            pos: [50.0, 0.0],
            is_money: false,
            quality: 1,
            genre: 0,
            detail: 0,
            magics: vec![(85, 120)],
        };
        assert!(!should_pick_drop(&cfg, &one_attr));

        // Both attributes meet min_value -> picked AND protected from selling!
        let good = AutoDrop {
            id: 3,
            pos: [50.0, 0.0],
            is_money: false,
            quality: 1,
            genre: 0,
            detail: 0,
            magics: vec![(85, 120), (89, 50)],
        };
        assert!(should_pick_drop(&cfg, &good));
        assert!(should_keep_item(&cfg, 1, 0, 0, &good.magics));

        // Hoàng Kim (quality >= 2) is ALWAYS picked & kept even without matching filter attributes
        let gold = AutoDrop {
            id: 4,
            pos: [50.0, 0.0],
            is_money: false,
            quality: 2,
            genre: 0,
            detail: 0,
            magics: vec![],
        };
        assert!(should_pick_drop(&cfg, &gold));
        assert!(should_keep_item(&cfg, 2, 0, 0, &[]));

        // Jewelry (detail 3/4/9) protected when save_jewelry is enabled
        assert!(should_keep_item(&cfg, 1, 0, 3, &[]));
        cfg.save_jewelry = false;
        assert!(!should_keep_item(&cfg, 1, 0, 3, &[]));
    }

    #[test]
    fn follow_pick_and_pick_fight_none_control_pickup_behavior() {
        let mut cfg = AutoConfig::default();
        cfg.follow_pick = false; // only near (<= 160px)
        let mut p = player();
        let far_drop = [AutoDrop {
            id: 1,
            pos: [300.0, 0.0],
            is_money: true,
            quality: 0,
            genre: 0,
            detail: 0,
            magics: vec![],
        }];
        let mut st = state_on();
        assert!(tick(&mut st, &input(&cfg, &p, &[], &far_drop, &[])).is_empty());

        // Safe zone blocks pickup unless pick_fight_none is enabled
        p.fight_state = 0;
        let near_drop = [AutoDrop {
            id: 2,
            pos: [80.0, 0.0],
            is_money: true,
            quality: 0,
            genre: 0,
            detail: 0,
            magics: vec![],
        }];
        assert_eq!(
            tick(&mut st, &input(&cfg, &p, &[], &near_drop, &[])),
            vec![AutoAction::SystemMessage(MSG_SAFE_ZONE)]
        );
        cfg.pick_fight_none = true;
        let mut st2 = state_on();
        assert_eq!(
            tick(&mut st2, &input(&cfg, &p, &[], &near_drop, &[])),
            vec![AutoAction::PickDrop(2)]
        );
    }
}
