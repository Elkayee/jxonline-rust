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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PartyKind {
    InviteOnly,
    AcceptOnly,
    #[default]
    InviteAndAccept,
}

impl PartyKind {
    pub fn next(self) -> Self {
        match self {
            Self::InviteOnly => Self::AcceptOnly,
            Self::AcceptOnly => Self::InviteAndAccept,
            Self::InviteAndAccept => Self::InviteOnly,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::InviteOnly => "Chỉ mời",
            Self::AcceptOnly => "Chỉ nhận",
            Self::InviteAndAccept => "Mời & nhận",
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
    // --- Follow, Waypoints, Party, AutoHorse (Tab 4: Hậu cần, VLOFFLINE `UiAutoPlay.ini`, #682) ---
    /// `Follow`: follow `follow_name` while farther than `follow_radius`.
    pub follow_enabled: bool,
    pub follow_name: String,
    pub follow_radius: f32,
    /// `MoveCK`: patrol/loop through same-map waypoints `[x, y]`.
    pub move_waypoints_enabled: bool,
    pub move_waypoints: Vec<[i32; 2]>,
    /// `Party` / `PartyKind` / `PTListL`: auto-invite or auto-accept party members.
    pub party_enabled: bool,
    pub party_kind: PartyKind,
    pub party_list: Vec<String>,
    /// `AutoHorseCK`: mount when moving far, dismount when skill cannot be used on horse.
    pub auto_horse: bool,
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
            follow_enabled: false,
            follow_name: String::new(),
            follow_radius: 180.0,
            move_waypoints_enabled: false,
            move_waypoints: Vec::new(),
            party_enabled: false,
            party_kind: PartyKind::InviteAndAccept,
            party_list: Vec::new(),
            auto_horse: false,
            return_to_anchor: true,
            auto_portal: false,
        }
    }
}

/// Plans follow movement (`Follow` / `FollowName` / `FollowRadius`).
/// On losing sight of the leader, walks to the last known position and stops.
pub fn plan_follow(
    cfg: &AutoConfig,
    state: &mut AutoState,
    player_pos: [f32; 2],
    leader_pos: Option<[f32; 2]>,
) -> Option<[f32; 2]> {
    if !cfg.follow_enabled || cfg.follow_name.trim().is_empty() {
        state.follow_last_pos = None;
        return None;
    }
    if let Some(pos) = leader_pos {
        state.follow_last_pos = Some(pos);
        if dist(player_pos, pos) > cfg.follow_radius {
            return Some(pos);
        }
        return None;
    }
    if let Some(last) = state.follow_last_pos {
        if dist(player_pos, last) <= 40.0 {
            state.follow_last_pos = None;
            return None;
        }
        return Some(last);
    }
    None
}

/// Returns the next same-map waypoint when `move_waypoints_enabled` is on (`MoveCK`).
pub fn next_waypoint(
    cfg: &AutoConfig,
    state: &mut AutoState,
    player_pos: [f32; 2],
) -> Option<[f32; 2]> {
    if !cfg.move_waypoints_enabled || cfg.move_waypoints.is_empty() {
        return None;
    }
    let idx = state.waypoint_idx % cfg.move_waypoints.len();
    let wp = [cfg.move_waypoints[idx][0] as f32, cfg.move_waypoints[idx][1] as f32];
    if dist(player_pos, wp) <= 60.0 {
        state.waypoint_idx = (idx + 1) % cfg.move_waypoints.len();
        let next = cfg.move_waypoints[state.waypoint_idx];
        return Some([next[0] as f32, next[1] as f32]);
    }
    Some(wp)
}

fn party_list_matches(list: &[String], name: &str) -> bool {
    if list.is_empty() {
        return true;
    }
    let needle = name.trim().to_lowercase();
    list.iter().any(|entry| entry.trim().to_lowercase() == needle)
}

pub fn should_auto_invite(cfg: &AutoConfig, name: &str) -> bool {
    cfg.party_enabled
        && matches!(cfg.party_kind, PartyKind::InviteOnly | PartyKind::InviteAndAccept)
        && party_list_matches(&cfg.party_list, name)
}

pub fn should_auto_accept(cfg: &AutoConfig, name: &str) -> bool {
    cfg.party_enabled
        && matches!(cfg.party_kind, PartyKind::AcceptOnly | PartyKind::InviteAndAccept)
        && party_list_matches(&cfg.party_list, name)
}

/// Returns `Some(true)` to mount when traveling far, `Some(false)` to dismount when a
/// combat skill cannot be used on horseback (`AutoHorseCK`).
pub fn desired_horse_state(
    cfg: &AutoConfig,
    currently_mounted: bool,
    travel_dist: f32,
    skill_horse_ok: bool,
) -> Option<bool> {
    if !cfg.auto_horse {
        return None;
    }
    if !skill_horse_ok && currently_mounted {
        return Some(false);
    }
    if travel_dist >= 320.0 && !currently_mounted {
        return Some(true);
    }
    None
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
    pub follow_last_pos: Option<[f32; 2]>,
    pub waypoint_idx: usize,
}

impl AutoState {
    /// Reset transient tracking when toggling Auto or changing maps.
    pub fn reset_tracking(&mut self) {
        self.warned_safe_zone = false;
        self.stuck_target = None;
        self.stuck_t = 0.0;
        self.blacklist.clear();
        self.follow_last_pos = None;
        self.waypoint_idx = 0;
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
            follow_enabled: true,
            follow_name: "Leader".into(),
            follow_radius: 200.0,
            move_waypoints_enabled: true,
            move_waypoints: vec![[100, 200], [300, 400]],
            party_enabled: true,
            party_kind: PartyKind::AcceptOnly,
            party_list: vec!["BanA".into()],
            auto_horse: true,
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
        assert!(!partial.follow_enabled);
        assert!(!partial.party_enabled);
        assert!(!partial.auto_horse);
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
    fn follow_waypoints_party_and_auto_horse_rules() {
        let mut cfg = AutoConfig::default();
        cfg.follow_enabled = true;
        cfg.follow_name = "TieuSuMuoi".into();
        cfg.follow_radius = 150.0;
        let mut st = state_on();

        // Within follow_radius -> stay put, record last known pos
        assert_eq!(plan_follow(&cfg, &mut st, [0.0, 0.0], Some([100.0, 0.0])), None);
        assert_eq!(st.follow_last_pos, Some([100.0, 0.0]));
        // Beyond follow_radius -> move toward leader
        assert_eq!(plan_follow(&cfg, &mut st, [0.0, 0.0], Some([300.0, 0.0])), Some([300.0, 0.0]));
        // Lost sight -> go to last known pos, then stop upon arrival
        assert_eq!(plan_follow(&cfg, &mut st, [0.0, 0.0], None), Some([300.0, 0.0]));
        assert_eq!(plan_follow(&cfg, &mut st, [280.0, 0.0], None), None);
        assert_eq!(st.follow_last_pos, None);

        // Waypoints loop
        cfg.move_waypoints_enabled = true;
        cfg.move_waypoints = vec![[100, 0], [300, 0]];
        assert_eq!(next_waypoint(&cfg, &mut st, [0.0, 0.0]), Some([100.0, 0.0]));
        assert_eq!(next_waypoint(&cfg, &mut st, [90.0, 0.0]), Some([300.0, 0.0]));
        assert_eq!(next_waypoint(&cfg, &mut st, [295.0, 0.0]), Some([100.0, 0.0]));

        // Party list & PartyKind
        cfg.party_enabled = true;
        cfg.party_kind = PartyKind::InviteOnly;
        cfg.party_list = vec!["HoaSon".into()];
        assert!(should_auto_invite(&cfg, "hoason"));
        assert!(!should_auto_invite(&cfg, "Khac"));
        assert!(!should_auto_accept(&cfg, "HoaSon"));
        cfg.party_kind = PartyKind::AcceptOnly;
        assert!(should_auto_accept(&cfg, "HoaSon"));

        // AutoHorseCK
        cfg.auto_horse = true;
        assert_eq!(desired_horse_state(&cfg, false, 400.0, true), Some(true));
        assert_eq!(desired_horse_state(&cfg, true, 50.0, false), Some(false));
        assert_eq!(desired_horse_state(&cfg, true, 400.0, true), None);
    }
}
