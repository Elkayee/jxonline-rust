//! Framework-independent Dã Tẩu (`VTautoQuest`) planner shared between Client Auto (`#684`)
//! and Simbot (`#665`).

use serde::{Deserialize, Serialize};

pub const DATAU_DAILY_LIMIT: u16 = 40;
pub const DATAU_REQUIRED_FREE_CELLS: i32 = 5;

/// The 6 Dã Tẩu reward categories in priority configuration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DaTauRewardKind {
    Exp,
    Item,
    Ore,
    Money,
    ReputeOrLuck,
    Random,
}

impl DaTauRewardKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Exp => "Kinh nghiệm",
            Self::Item => "Vật phẩm",
            Self::Ore => "Khoáng thạch",
            Self::Money => "Ngân lượng",
            Self::ReputeOrLuck => "Danh vọng/Phúc duyên",
            Self::Random => "Ngẫu nhiên",
        }
    }
}

/// Dã Tẩu quest categories exposed to the planner.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DaTauTaskKind {
    BuyItem { price_silver: i32 },
    FindItem,
    ViewItem,
    MapShard,
    GainExp,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DaTauAutoConfig {
    pub enabled: bool,
    /// Per-quest silver budget in vạn (`1` vạn = `10_000` lượng).
    pub budget_van: i32,
    /// Defaults to `false` so canceling never unexpectedly wipes a streak.
    pub auto_cancel: bool,
    /// When a quest cannot be completed, fall back to the saved training spot.
    pub fallback_train: bool,
    pub fallback_spot: Option<(i32, i32, i32)>,
    pub reward_priority: [DaTauRewardKind; 6],
}

impl Default for DaTauAutoConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            budget_van: 10,
            auto_cancel: false,
            fallback_train: true,
            fallback_spot: None,
            reward_priority: [
                DaTauRewardKind::Exp,
                DaTauRewardKind::Money,
                DaTauRewardKind::Item,
                DaTauRewardKind::Ore,
                DaTauRewardKind::ReputeOrLuck,
                DaTauRewardKind::Random,
            ],
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DaTauState {
    pub daily_done: u16,
    pub streak: u32,
    pub free_bag_cells: i32,
    pub player_money: i32,
    pub has_active_quest: bool,
    pub quest_complete: bool,
    pub reward_ready: bool,
    pub quest_kind: Option<DaTauTaskKind>,
    pub cancel_left: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DaTauAction {
    Idle,
    StopDailyLimit,
    WaitBagSpace,
    AcceptQuest,
    BuyQuestItem { cost_silver: i32 },
    TurnInQuest,
    PickReward(DaTauRewardKind),
    CancelQuest,
    FallbackToTrain(Option<(i32, i32, i32)>),
    PauseUnsupported,
}

/// Choose the highest-priority reward present in `available` (or `Random` if none match).
pub fn pick_reward(
    priority: &[DaTauRewardKind; 6],
    available: &[DaTauRewardKind],
) -> DaTauRewardKind {
    if available.is_empty() {
        return priority[0];
    }
    for pref in priority {
        if available.contains(pref) {
            return *pref;
        }
    }
    available[0]
}

/// Compute the next deterministic step for the Dã Tẩu automation loop.
pub fn plan_datau_step(
    cfg: &DaTauAutoConfig,
    st: &DaTauState,
    available_rewards: &[DaTauRewardKind],
) -> DaTauAction {
    if !cfg.enabled {
        return DaTauAction::Idle;
    }
    if st.daily_done >= DATAU_DAILY_LIMIT {
        return DaTauAction::StopDailyLimit;
    }
    if st.reward_ready {
        if st.free_bag_cells < DATAU_REQUIRED_FREE_CELLS {
            return DaTauAction::WaitBagSpace;
        }
        return DaTauAction::PickReward(pick_reward(&cfg.reward_priority, available_rewards));
    }
    if !st.has_active_quest {
        return DaTauAction::AcceptQuest;
    }
    if st.quest_complete {
        if st.free_bag_cells < DATAU_REQUIRED_FREE_CELLS {
            return DaTauAction::WaitBagSpace;
        }
        return DaTauAction::TurnInQuest;
    }

    match st.quest_kind {
        Some(DaTauTaskKind::BuyItem { price_silver }) => {
            let budget = (cfg.budget_van.max(0) as i64).saturating_mul(10_000);
            if (price_silver as i64) <= budget && (st.player_money as i64) >= (price_silver as i64)
            {
                DaTauAction::BuyQuestItem {
                    cost_silver: price_silver,
                }
            } else if cfg.auto_cancel && st.cancel_left > 0 {
                DaTauAction::CancelQuest
            } else if cfg.fallback_train {
                DaTauAction::FallbackToTrain(cfg.fallback_spot)
            } else {
                DaTauAction::PauseUnsupported
            }
        }
        Some(_) | None => {
            if cfg.auto_cancel && st.cancel_left > 0 {
                DaTauAction::CancelQuest
            } else if cfg.fallback_train {
                DaTauAction::FallbackToTrain(cfg.fallback_spot)
            } else {
                DaTauAction::PauseUnsupported
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn respects_daily_limit_and_free_bag_cells() {
        let mut cfg = DaTauAutoConfig::default();
        cfg.enabled = true;

        let st_limit = DaTauState {
            daily_done: 40,
            ..Default::default()
        };
        assert_eq!(plan_datau_step(&cfg, &st_limit, &[]), DaTauAction::StopDailyLimit);

        let st_turnin_full = DaTauState {
            daily_done: 5,
            has_active_quest: true,
            quest_complete: true,
            free_bag_cells: 4,
            ..Default::default()
        };
        assert_eq!(plan_datau_step(&cfg, &st_turnin_full, &[]), DaTauAction::WaitBagSpace);

        let st_turnin_ok = DaTauState {
            free_bag_cells: 5,
            ..st_turnin_full
        };
        assert_eq!(plan_datau_step(&cfg, &st_turnin_ok, &[]), DaTauAction::TurnInQuest);
    }

    #[test]
    fn picks_highest_priority_reward() {
        let mut cfg = DaTauAutoConfig::default();
        cfg.enabled = true;
        cfg.reward_priority = [
            DaTauRewardKind::Ore,
            DaTauRewardKind::Item,
            DaTauRewardKind::Exp,
            DaTauRewardKind::Money,
            DaTauRewardKind::ReputeOrLuck,
            DaTauRewardKind::Random,
        ];
        let st = DaTauState {
            reward_ready: true,
            free_bag_cells: 6,
            ..Default::default()
        };
        let avail = [DaTauRewardKind::Money, DaTauRewardKind::Item];
        assert_eq!(
            plan_datau_step(&cfg, &st, &avail),
            DaTauAction::PickReward(DaTauRewardKind::Item)
        );
    }

    #[test]
    fn buy_item_checks_budget_and_falls_back_without_canceling_by_default() {
        let mut cfg = DaTauAutoConfig::default();
        cfg.enabled = true;
        cfg.budget_van = 5; // 50_000 lượng
        cfg.fallback_spot = Some((53, 1200, 1400));

        // Affordable -> buys item
        let st_ok = DaTauState {
            has_active_quest: true,
            quest_kind: Some(DaTauTaskKind::BuyItem { price_silver: 40_000 }),
            player_money: 60_000,
            ..Default::default()
        };
        assert_eq!(
            plan_datau_step(&cfg, &st_ok, &[]),
            DaTauAction::BuyQuestItem { cost_silver: 40_000 }
        );

        // Over budget & auto_cancel=false -> falls back to training spot, does NOT cancel!
        let st_exp = DaTauState {
            has_active_quest: true,
            quest_kind: Some(DaTauTaskKind::BuyItem { price_silver: 80_000 }),
            player_money: 100_000,
            cancel_left: 3,
            ..Default::default()
        };
        assert_eq!(
            plan_datau_step(&cfg, &st_exp, &[]),
            DaTauAction::FallbackToTrain(Some((53, 1200, 1400)))
        );
    }
}
