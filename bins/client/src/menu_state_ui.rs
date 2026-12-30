//! Overhead player menu-state icons (`data/client/spr/npcres/style/menustate01.spr..04.spr`)
//! and trade-open banner text (`#620`, `#621`).
//!
//! Server wire protocol:
//! - `menu_state <player_id> <state> [banner]` (`0` = normal, `1` = team open, `2` = trade open, `3` = trading)
//! - `team_open_state <0|1>` (leader's own recruitment flag)

use std::collections::HashMap;

use bevy::prelude::*;

use crate::files::Files;
use crate::hud_ui::PlayerStats;
use crate::ui::load_spr_frames;
use crate::{fnv1a_acct, Form, Player, RemotePlayerMark};

pub const MENU_STATE_NORMAL: u8 = 0;
pub const MENU_STATE_TEAM_OPEN: u8 = 1;
pub const MENU_STATE_TRADE_OPEN: u8 = 2;
pub const MENU_STATE_TRADING: u8 = 3;

/// Original SHXT 2006 sprite paths relative to `data/client`.
pub const MENUSTATE_SPR_PATHS: [&str; 4] = [
    r"\spr\npcres\style\menustate01.spr",
    r"\spr\npcres\style\menustate02.spr",
    r"\spr\npcres\style\menustate03.spr",
    r"\spr\npcres\style\menustate04.spr",
];

/// Vertical offset above the player's anchor (above name/HP bars at y=82 on foot, +22 mounted).
pub const ICON_OFFSET_Y: f32 = 106.0;
pub const HORSE_LIFT_Y: f32 = 22.0;
pub const BANNER_OFFSET_Y: f32 = 124.0;
/// Z offset matching overhead nameplate layer (`150.0` local).
const OVERHEAD_Z: f32 = 151.0;

/// Loaded handles for `menustate01.spr..04.spr`.
#[derive(Resource, Default)]
pub struct MenuStateIcons {
    pub handles: [Option<Handle<Image>>; 4],
}

impl MenuStateIcons {
    pub fn load(files: &Files, images: &mut Assets<Image>) -> Self {
        let handles = std::array::from_fn(|i| load_spr_frames(files, images, MENUSTATE_SPR_PATHS[i]).into_iter().next());
        Self { handles }
    }

    pub fn for_state(&self, state: u8) -> Option<Handle<Image>> {
        match state {
            MENU_STATE_TEAM_OPEN => self.handles[0].clone(),
            MENU_STATE_TRADE_OPEN => self.handles[1].clone(),
            MENU_STATE_TRADING => self.handles[2].clone(),
            4 => self.handles[3].clone(),
            _ => None,
        }
    }
}

/// Runtime menu-state tracking for self and nearby players.
#[derive(Resource, Default, Debug)]
pub struct MenuStates {
    pub self_state: u8,
    pub self_banner: String,
    pub others: HashMap<u32, (u8, String)>,
    /// Open trade-banner input prompt (`#621`).
    pub banner_prompt_open: bool,
    pub banner_draft: String,
}

impl MenuStates {
    pub fn clear(&mut self) {
        self.self_state = MENU_STATE_NORMAL;
        self.self_banner.clear();
        self.others.clear();
        self.banner_prompt_open = false;
        self.banner_draft.clear();
    }

    /// Consume `menu_state <player_id> <state> [banner]` lines.
    pub fn handle_line(&mut self, line: &str, my_id: u32) -> bool {
        let mut parts = line.split_whitespace();
        let Some("menu_state") = parts.next() else {
            return false;
        };
        let (Some(pid), Some(state)) = (
            parts.next().and_then(|s| s.parse::<u32>().ok()),
            parts.next().and_then(|s| s.parse::<u8>().ok()),
        ) else {
            return true;
        };
        let banner = if state == MENU_STATE_TRADE_OPEN {
            parts.collect::<Vec<_>>().join(" ")
        } else {
            String::new()
        };
        if pid == my_id {
            self.self_state = state;
            self.self_banner = banner;
        } else if state == MENU_STATE_NORMAL {
            self.others.remove(&pid);
        } else {
            self.others.insert(pid, (state, banner));
        }
        true
    }

    /// True when remote player `player_id` currently advertises open party recruitment (`MENU_STATE_TEAM_OPEN`).
    pub fn is_team_open(&self, player_id: u32) -> bool {
        self.others
            .get(&player_id)
            .is_some_and(|(st, _)| *st == MENU_STATE_TEAM_OPEN)
    }

    /// Mirror local leader's `team_open_state` into `self_state` without overriding trade states.
    pub fn sync_team_open(&mut self, is_open: bool) {
        if is_open && matches!(self.self_state, MENU_STATE_NORMAL | MENU_STATE_TEAM_OPEN) {
            self.self_state = MENU_STATE_TEAM_OPEN;
        } else if !is_open && self.self_state == MENU_STATE_TEAM_OPEN {
            self.self_state = MENU_STATE_NORMAL;
        }
    }
}

#[derive(Component)]
pub struct MenuStateIconMarker {
    pub owner_id: u32,
}

#[derive(Component)]
pub struct MenuStateBannerMarker {
    pub owner_id: u32,
}

/// Spawns/updates overhead `menustate01..04.spr` icons and trade-open banners for self & remotes.
pub fn sync_menu_state_overhead(
    mut commands: Commands,
    icons: Option<Res<MenuStateIcons>>,
    states: Res<MenuStates>,
    stats: Res<PlayerStats>,
    form: Res<Form>,
    local_q: Query<&Transform, With<Player>>,
    remote_q: Query<(&RemotePlayerMark, &Transform)>,
    mut icon_q: Query<
        (Entity, &MenuStateIconMarker, &mut Sprite, &mut Transform, &mut Visibility),
        (Without<Player>, Without<RemotePlayerMark>, Without<MenuStateBannerMarker>),
    >,
    mut banner_q: Query<
        (Entity, &MenuStateBannerMarker, &mut Text2d, &mut Transform, &mut Visibility),
        (Without<Player>, Without<RemotePlayerMark>, Without<MenuStateIconMarker>),
    >,
) {
    if !form.in_game {
        for (ent, ..) in &icon_q {
            commands.entity(ent).despawn();
        }
        for (ent, ..) in &banner_q {
            commands.entity(ent).despawn();
        }
        return;
    }
    let Some(icons) = icons else {
        return;
    };
    let my_id = fnv1a_acct(&form.account);
    let mut active: HashMap<u32, (Vec3, bool, u8, &str)> = HashMap::new();
    if states.self_state != MENU_STATE_NORMAL {
        if let Ok(tf) = local_q.single() {
            active.insert(my_id, (tf.translation, stats.horse, states.self_state, states.self_banner.as_str()));
        }
    }
    for (mark, tf) in &remote_q {
        if let Some((st, banner)) = states.others.get(&mark.id) {
            if *st != MENU_STATE_NORMAL {
                active.insert(mark.id, (tf.translation, mark.horse, *st, banner.as_str()));
            }
        }
    }

    let mut seen_icons = std::collections::HashSet::new();
    for (ent, marker, mut sprite, mut tf, mut vis) in &mut icon_q {
        if let Some(&(pos, horse, st, _)) = active.get(&marker.owner_id) {
            if let Some(handle) = icons.for_state(st) {
                let y_off = ICON_OFFSET_Y + if horse { HORSE_LIFT_Y } else { 0.0 };
                if sprite.image != handle {
                    sprite.image = handle;
                }
                tf.translation = Vec3::new(pos.x.round(), (pos.y + y_off).round(), pos.z + OVERHEAD_Z);
                *vis = Visibility::Visible;
                seen_icons.insert(marker.owner_id);
                continue;
            }
        }
        commands.entity(ent).despawn();
    }

    let mut seen_banners = std::collections::HashSet::new();
    for (ent, marker, mut text, mut tf, mut vis) in &mut banner_q {
        if let Some(&(pos, horse, st, banner)) = active.get(&marker.owner_id) {
            if st == MENU_STATE_TRADE_OPEN && !banner.is_empty() {
                let y_off = BANNER_OFFSET_Y + if horse { HORSE_LIFT_Y } else { 0.0 };
                if text.0 != banner {
                    text.0 = banner.to_string();
                }
                tf.translation = Vec3::new(pos.x.round(), (pos.y + y_off).round(), pos.z + OVERHEAD_Z + 1.0);
                *vis = Visibility::Visible;
                seen_banners.insert(marker.owner_id);
                continue;
            }
        }
        commands.entity(ent).despawn();
    }

    for (owner_id, (pos, horse, st, banner)) in active {
        if !seen_icons.contains(&owner_id) {
            if let Some(handle) = icons.for_state(st) {
                let y_off = ICON_OFFSET_Y + if horse { HORSE_LIFT_Y } else { 0.0 };
                commands.spawn((
                    Sprite::from_image(handle),
                    Transform::from_xyz(pos.x.round(), (pos.y + y_off).round(), pos.z + OVERHEAD_Z),
                    Visibility::Visible,
                    MenuStateIconMarker { owner_id },
                ));
            }
        }
        if !seen_banners.contains(&owner_id) && st == MENU_STATE_TRADE_OPEN && !banner.is_empty() {
            let y_off = BANNER_OFFSET_Y + if horse { HORSE_LIFT_Y } else { 0.0 };
            commands.spawn((
                Text2d::new(banner.to_string()),
                TextFont::from_font_size(12.0),
                TextColor(Color::srgb_u8(255, 232, 128)),
                Transform::from_xyz(pos.x.round(), (pos.y + y_off).round(), pos.z + OVERHEAD_Z + 1.0),
                Visibility::Visible,
                MenuStateBannerMarker { owner_id },
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_menu_state_self_and_remote_lines() {
        let mut st = MenuStates::default();
        assert!(st.handle_line("menu_state 10 1", 10));
        assert_eq!(st.self_state, MENU_STATE_TEAM_OPEN);
        assert!(st.self_banner.is_empty());

        assert!(st.handle_line("menu_state 10 2 Ban do hoang kim", 10));
        assert_eq!(st.self_state, MENU_STATE_TRADE_OPEN);
        assert_eq!(st.self_banner, "Ban do hoang kim");

        assert!(st.handle_line("menu_state 20 2 Mua thuoc", 10));
        assert_eq!(st.others.get(&20).unwrap(), &(2, "Mua thuoc".to_string()));

        assert!(st.handle_line("menu_state 20 0", 10));
        assert!(!st.others.contains_key(&20));

        assert!(st.handle_line("menu_state 10 0", 10));
        assert_eq!(st.self_state, MENU_STATE_NORMAL);
        assert!(st.self_banner.is_empty());
    }

    #[test]
    fn sync_team_open_never_overrides_trade_state() {
        let mut st = MenuStates::default();
        st.sync_team_open(true);
        assert_eq!(st.self_state, MENU_STATE_TEAM_OPEN);

        st.self_state = MENU_STATE_TRADE_OPEN;
        st.sync_team_open(false);
        assert_eq!(st.self_state, MENU_STATE_TRADE_OPEN);
    }

    #[cfg_attr(no_client_data, ignore = "cần data/client")]
    #[test]
    fn decodes_all_four_menustate_spr_files() {
        let client_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/client");
        for name in ["menustate01.spr", "menustate02.spr", "menustate03.spr", "menustate04.spr"] {
            let path = client_dir.join("spr/npcres/style").join(name);
            let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("read {path:?}: {e}"));
            let spr = jx_spr::decode(&bytes).unwrap_or_else(|e| panic!("decode {name}: {e:?}"));
            assert!(spr.width > 0 && spr.height > 0, "{name} has empty dimensions");
            assert!(spr.frame(0).is_some(), "{name} missing frame 0");
        }
    }
}
