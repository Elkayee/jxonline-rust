//! Authentic SHXT 2006 Friend window (`F6` / HUD `"Friend"`, `聊天主窗口.ini` / `KUiChatCentre`)
//! and 1-on-1 private chat dialog (`你一句我一句聊天.ini`, `MaxLen = 245`).
//!
//! RE reference: `re/dump/game_y_unpacked.exe` (`RE.md` Phần 29.2):
//! - 4 unit tabs: `Hảo hữu`, `Thân nhân` (brothers + mate), `Cừu nhân`, `Khác` (blacklist).
//! - Member colors from `聊天主窗口.ini` `[MemberList]`: online `(255, 255, 0)`, offline `(0, 135, 133)`.
//! - Two 3-item right-click menus (`0x5391e8..0x5391ff`):
//!   - Group: `Nhóm mới lập`, `Nhóm trùng tên`, `Lược bỏ nhóm`.
//!   - Member: `Gửi tin tức`, `Lược bỏ`, `Di động đến nhóm khác`.
//! - Incoming friend invite prompt (`0x53a1c0`): `"%s hy vọng cùng với Bạn trở thành hảo hữu"`
//!   with `Đồng ý` / `Cự tuyệt` / `Xem nhẹ`.

use std::collections::{HashMap, HashSet, VecDeque};

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::prelude::*;

use crate::audio::{Audio, UiSound};
use crate::bitmap_font::{Align, BitmapText};
use crate::chat_ui::ChatState;
use crate::files::Files;
use crate::hud_ui::UiBlocker;
use crate::ui::load_spr_frames;
#[cfg(test)]
use crate::ui::Ini;
use crate::ui_manager::{UiLayer, UiLayoutMetrics, UiPointerState, UiSurface, UiSurfaceKind};
use crate::{Form, Net};

pub const DEFAULT_FRIEND_GROUP: &str = "Hảo hữu";
pub const WHISPER_MAX_LEN: usize = 245;

// Exact SHXT 2006 `聊天主窗口.ini` colors.
pub const COLOR_ONLINE: Color = Color::srgb_u8(255, 255, 0);
pub const COLOR_OFFLINE: Color = Color::srgb_u8(0, 135, 133);
const COLOR_SELECTED: Color = Color::srgb_u8(0, 255, 0);
const COLOR_SELECTED_BG: Color = Color::srgb_u8(0, 50, 0);
const COLOR_HIGHLIGHT: Color = Color::srgb_u8(255, 126, 0);
const COLOR_GROUP_TEXT: Color = Color::srgb_u8(254, 255, 195);
const COLOR_UNIT_TEXT: Color = Color::srgb_u8(218, 255, 165);
const COLOR_UNIT_SEL: Color = Color::srgb_u8(255, 253, 122);
const COLOR_UNIT_OVER: Color = Color::srgb_u8(0, 255, 0);
const COLOR_WHISPER_NAME: Color = Color::srgb_u8(125, 255, 216);
const COLOR_WHISPER_PEER: Color = Color::srgb_u8(255, 202, 255);
const COLOR_WHISPER_SELF: Color = Color::srgb_u8(255, 249, 148);
const PANEL_BG: Color = Color::srgba(0.07, 0.07, 0.06, 0.96);
const BORDER_GOLD: Color = Color::srgba(0.86, 0.70, 0.36, 0.90);
const HOVER_BG: Color = Color::srgba(0.70, 0.56, 0.28, 0.35);

// Exact geometry from `聊天主窗口.ini` & real `.spr` frame headers:
// - `好友qq－上部分.spr`: 124x80 (y=0..24 "LIÊN LẠC", y=27..40 & 46..59 4 unit slots, y=67..77 ScrollUp)
// - `好友qq－中部分.spr`: 120x14 tiled for rows 0..VISIBLE_ROWS-1 (row VISIBLE_ROWS-1 sits on TailImg y=0..14)
// - `好友qq－下部分.spr`: 124x76 (y=0..14 last row, y=16..26 ScrollDown, y=30..48 Invisible, y=54..72 Find/Close)
const SCALE: f32 = 1.24;
const MAIN_W: f32 = 124.0;
const TOP_H: f32 = 80.0;
const MID_ROW_H: f32 = 14.0;
const VISIBLE_ROWS: usize = 10;
const MID_H: f32 = MID_ROW_H * (VISIBLE_ROWS - 1) as f32; // 126 px; last row sits on TailImg y=0..14
const TAIL_Y: f32 = TOP_H + MID_H; // 206 px
const TAIL_H: f32 = 76.0;
const PANEL_H: f32 = TAIL_Y + TAIL_H; // 282 px
const LIST_LEFT: f32 = 6.0;
const LIST_W: f32 = 112.0;
const PANEL_TOP_BELOW_MINIMAP: f32 = 188.0;
const PANEL_LAYER: i32 = UiLayer::POPUP - 1;

const SPR_TOP: &str = r"\Spr\Ui3\好友qq\好友QQ－上部分.spr";
const SPR_MID: &str = r"\Spr\Ui3\好友qq\好友QQ－中部分.spr";
const SPR_TAIL: &str = r"\Spr\Ui3\好友qq\好友QQ－下部分.spr";
const SPR_GROUP: &str = r"\Spr\Ui3\好友qq\好友QQ－组按钮.spr";
const SPR_FIND: &str = r"\Spr\Ui3\好友qq\好友－查找.spr";
const SPR_CLOSE: &str = r"\Spr\Ui3\好友qq\好友－关闭.spr";
const SPR_SCROLL_UP: &str = r"\Spr\Ui3\好友qq\QQ主界面向上按钮.spr";
const SPR_SCROLL_DOWN: &str = r"\Spr\Ui3\好友qq\QQ主界面向下按钮.spr";
const SPR_INVISIBLE: &str = r"\Spr\Ui3\好友qq\好友－隐身.spr";

const WHISPER_ROWS: usize = 8;

/// The 4 SHXT 2006 relationship units in `聊天主窗口.ini`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FriendUnit {
    #[default]
    Friend,
    Brother,
    Enemy,
    Other,
}

impl FriendUnit {
    pub const ALL: [Self; 4] = [Self::Friend, Self::Brother, Self::Enemy, Self::Other];

    pub fn label(self) -> &'static str {
        match self {
            Self::Friend => "Hảo hữu",
            Self::Brother => "Thân nhân",
            Self::Enemy => "Cừu nhân",
            Self::Other => "Khác",
        }
    }

    fn rect(self) -> (f32, f32, f32, f32) {
        // Exact `[UnitBtn*]` coordinates inside `好友qq－上部分.spr` (124x80) from `聊天主窗口.ini`.
        match self {
            Self::Friend => (5.0, 27.0, 55.0, 13.0),
            Self::Brother => (64.0, 27.0, 55.0, 13.0),
            Self::Enemy => (5.0, 46.0, 55.0, 13.0),
            Self::Other => (64.0, 46.0, 55.0, 13.0),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FriendRow {
    pub name: String,
    pub group: String,
    pub online: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SimpleRow {
    pub name: String,
    pub online: bool,
    pub is_mate: bool,
}

/// One visual row in the Friend panel list (either a collapsible group header or a member).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListRow {
    Group {
        name: String,
        online_count: usize,
        total_count: usize,
        collapsed: bool,
    },
    Member {
        name: String,
        online: bool,
        unit: FriendUnit,
        is_mate: bool,
    },
}

/// Result returned by [`FriendState::handle_line`] for side-effects (e.g. `FriendOnline` audio).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FriendNetEvent {
    Ignored,
    Handled,
    FriendCameOnline,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FriendContextMenu {
    Member {
        name: String,
        unit: FriendUnit,
        pos: Vec2,
    },
    Group {
        group: String,
        pos: Vec2,
    },
    MoveGroup {
        friend: String,
        pos: Vec2,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PromptKind {
    AddFriend,
    AddBlacklist,
    NewGroup,
    RenameGroup { old_name: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FriendTextPrompt {
    pub kind: PromptKind,
    pub draft: String,
}

impl FriendTextPrompt {
    pub fn title(&self) -> String {
        match &self.kind {
            PromptKind::AddFriend => "Thêm bạn hữu (nhập tên):".into(),
            PromptKind::AddBlacklist => "Thêm sổ bìa đen (nhập tên):".into(),
            PromptKind::NewGroup => "Điền nhập tên của nhóm mới:".into(),
            PromptKind::RenameGroup { old_name } => format!("Đổi tên nhóm [{old_name}]:"),
        }
    }

    pub fn build_command(&self) -> Option<String> {
        let val = self.draft.trim();
        if val.is_empty() {
            return None;
        }
        let tok = wire_token(val);
        Some(match &self.kind {
            PromptKind::AddFriend => format!("friend_invite {tok}"),
            PromptKind::AddBlacklist => format!("blacklist_add {tok}"),
            PromptKind::NewGroup => format!("friend_group_add {tok}"),
            PromptKind::RenameGroup { old_name } => {
                format!("friend_group_rename {} {tok}", wire_token(old_name))
            }
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WhisperDialog {
    pub peer: String,
    pub draft: String,
}

#[derive(Resource, Default)]
pub struct FriendState {
    pub open: bool,
    pub synced: bool,
    pub active_unit: FriendUnit,
    pub invisible: bool,
    pub groups: Vec<String>,
    pub collapsed_groups: HashSet<String>,
    pub friends: Vec<FriendRow>,
    pub brothers: Vec<SimpleRow>,
    pub enemies: Vec<SimpleRow>,
    pub blacklist: Vec<String>,
    pub scroll: usize,
    pub selected: Option<String>,
    pub pending_invites: VecDeque<String>,
    pub context_menu: Option<FriendContextMenu>,
    pub text_prompt: Option<FriendTextPrompt>,
    pub whisper_box: Option<WhisperDialog>,
    pub whisper_logs: HashMap<String, Vec<(bool, String)>>,
    building_sync: bool,
    last_click: Option<(String, f64)>,
}

pub fn wire_token(s: &str) -> String {
    s.trim().replace(' ', "_")
}

pub fn decode_wire_token(s: &str) -> String {
    s.trim().replace('_', " ")
}

/// Returns the authentic SHXT 2006 color for a member row (`聊天主窗口.ini` `[MemberList]`).
pub fn member_color(online: bool, selected: bool, hovered: bool) -> Color {
    if selected {
        COLOR_SELECTED
    } else if hovered {
        COLOR_HIGHLIGHT
    } else if online {
        COLOR_ONLINE
    } else {
        COLOR_OFFLINE
    }
}

impl FriendState {
    pub fn blocks_keyboard(&self) -> bool {
        self.text_prompt.is_some() || self.whisper_box.is_some()
    }

    pub fn is_friend(&self, name: &str) -> bool {
        let dec = decode_wire_token(name);
        self.friends.iter().any(|f| f.name == name || f.name == dec)
    }

    pub fn is_blacklisted(&self, name: &str) -> bool {
        let dec = decode_wire_token(name);
        self.blacklist.iter().any(|n| n == name || n == &dec)
    }

    pub fn close_overlays(&mut self) -> bool {
        if self.context_menu.take().is_some() {
            return true;
        }
        if self.text_prompt.take().is_some() {
            return true;
        }
        if self.whisper_box.take().is_some() {
            return true;
        }
        false
    }

    /// Opens the 1-on-1 whisper dialog (`你一句我一句聊天.ini`) for `peer` and prefills `/<peer> ` in main chat.
    pub fn open_whisper_for(&mut self, peer: &str, chat: &mut ChatState) {
        let clean = decode_wire_token(peer);
        if clean.is_empty() {
            return;
        }
        chat.prefill_whisper(&clean);
        self.whisper_box = Some(WhisperDialog {
            peer: clean,
            draft: String::new(),
        });
    }

    /// Records an incoming or outgoing whisper line (`chat whisper <sender> <body>`) into 1-on-1 history.
    pub fn record_whisper(&mut self, sender: &str, body: &str) {
        let (is_self, peer) = if let Some(target) = sender.strip_prefix("->") {
            (true, decode_wire_token(target))
        } else {
            (false, decode_wire_token(sender))
        };
        if peer.is_empty() {
            return;
        }
        let log = self.whisper_logs.entry(peer).or_default();
        log.push((is_self, body.to_string()));
        if log.len() > 100 {
            log.drain(0..log.len() - 100);
        }
    }

    /// Builds the flattened visual rows for the currently active relationship unit tab.
    pub fn visible_rows(&self) -> Vec<ListRow> {
        match self.active_unit {
            FriendUnit::Friend => {
                let mut out = Vec::new();
                let mut group_order = vec![DEFAULT_FRIEND_GROUP.to_string()];
                for g in &self.groups {
                    if g != DEFAULT_FRIEND_GROUP && !group_order.contains(g) {
                        group_order.push(g.clone());
                    }
                }
                for grp in group_order {
                    let mut members: Vec<&FriendRow> =
                        self.friends.iter().filter(|f| f.group == grp).collect();
                    // Online members first, then alphabetical.
                    members.sort_by(|a, b| b.online.cmp(&a.online).then_with(|| a.name.cmp(&b.name)));
                    let online_count = members.iter().filter(|m| m.online).count();
                    let collapsed = self.collapsed_groups.contains(&grp);
                    out.push(ListRow::Group {
                        name: grp,
                        online_count,
                        total_count: members.len(),
                        collapsed,
                    });
                    if !collapsed {
                        for m in members {
                            out.push(ListRow::Member {
                                name: m.name.clone(),
                                online: m.online,
                                unit: FriendUnit::Friend,
                                is_mate: false,
                            });
                        }
                    }
                }
                out
            }
            FriendUnit::Brother => {
                let mut sorted = self.brothers.clone();
                sorted.sort_by(|a, b| {
                    b.is_mate
                        .cmp(&a.is_mate)
                        .then_with(|| b.online.cmp(&a.online))
                        .then_with(|| a.name.cmp(&b.name))
                });
                sorted
                    .into_iter()
                    .map(|m| ListRow::Member {
                        name: m.name,
                        online: m.online,
                        unit: FriendUnit::Brother,
                        is_mate: m.is_mate,
                    })
                    .collect()
            }
            FriendUnit::Enemy => {
                let mut sorted = self.enemies.clone();
                sorted.sort_by(|a, b| b.online.cmp(&a.online).then_with(|| a.name.cmp(&b.name)));
                sorted
                    .into_iter()
                    .map(|m| ListRow::Member {
                        name: m.name,
                        online: m.online,
                        unit: FriendUnit::Enemy,
                        is_mate: false,
                    })
                    .collect()
            }
            FriendUnit::Other => {
                let mut sorted = self.blacklist.clone();
                sorted.sort();
                sorted
                    .into_iter()
                    .map(|name| ListRow::Member {
                        name,
                        online: false,
                        unit: FriendUnit::Other,
                        is_mate: false,
                    })
                    .collect()
            }
        }
    }

    pub fn scroll_by(&mut self, delta: i32) {
        let total = self.visible_rows().len();
        let max_scroll = total.saturating_sub(VISIBLE_ROWS);
        self.scroll = self.scroll.saturating_add_signed(delta as isize).min(max_scroll);
    }

    pub fn select_unit(&mut self, unit: FriendUnit) {
        if self.active_unit != unit {
            self.active_unit = unit;
            self.scroll = 0;
            self.selected = None;
            self.context_menu = None;
        }
    }

    /// Parses a server line belonging to the #727 social protocol.
    pub fn handle_line(&mut self, line: &str) -> FriendNetEvent {
        let parts: Vec<&str> = line.split_whitespace().collect();
        match parts.first().copied() {
            Some("friend_sync_begin") => {
                self.building_sync = true;
                self.synced = true;
                self.invisible = parts.get(1).copied() == Some("1");
                self.groups.clear();
                self.friends.clear();
                self.brothers.clear();
                self.enemies.clear();
                self.blacklist.clear();
                FriendNetEvent::Handled
            }
            Some("friend_group") => {
                if let Some(g) = parts.get(1).map(|s| decode_wire_token(s)) {
                    if !g.is_empty() && g != DEFAULT_FRIEND_GROUP && !self.groups.contains(&g) {
                        self.groups.push(g);
                    }
                }
                FriendNetEvent::Handled
            }
            Some("friend_entry") => {
                let kind = parts.get(1).copied().unwrap_or("");
                let name = parts.get(2).map(|s| decode_wire_token(s)).unwrap_or_default();
                let group = parts
                    .get(3)
                    .map(|s| decode_wire_token(s))
                    .unwrap_or_else(|| DEFAULT_FRIEND_GROUP.to_string());
                let online = parts.get(4).copied() == Some("1");
                if !name.is_empty() {
                    match kind {
                        "friend" => {
                            if !self.friends.iter().any(|f| f.name == name) {
                                self.friends.push(FriendRow { name, group, online });
                            }
                        }
                        "brother" => {
                            if !self.brothers.iter().any(|b| b.name == name) {
                                self.brothers.push(SimpleRow { name, online, is_mate: false });
                            }
                        }
                        "mate" => {
                            if !self.brothers.iter().any(|b| b.name == name) {
                                self.brothers.push(SimpleRow { name, online, is_mate: true });
                            }
                        }
                        "enemy" => {
                            if !self.enemies.iter().any(|e| e.name == name) {
                                self.enemies.push(SimpleRow { name, online, is_mate: false });
                            }
                        }
                        "blacklist" => {
                            if !self.blacklist.contains(&name) {
                                self.blacklist.push(name);
                            }
                        }
                        _ => {}
                    }
                }
                FriendNetEvent::Handled
            }
            Some("friend_sync_end") => {
                self.building_sync = false;
                self.synced = true;
                FriendNetEvent::Handled
            }
            Some("friend_invited") => {
                if let Some(req) = parts.get(1).map(|s| decode_wire_token(s)) {
                    if !req.is_empty() && !self.pending_invites.iter().any(|n| n == &req) {
                        self.pending_invites.push_back(req);
                    }
                }
                FriendNetEvent::Handled
            }
            Some("friend_added") => {
                if let Some(name) = parts.get(1).map(|s| decode_wire_token(s)) {
                    let group = parts
                        .get(2)
                        .map(|s| decode_wire_token(s))
                        .unwrap_or_else(|| DEFAULT_FRIEND_GROUP.to_string());
                    let online = parts.get(3).copied() == Some("1");
                    self.pending_invites.retain(|n| n != &name);
                    if let Some(existing) = self.friends.iter_mut().find(|f| f.name == name) {
                        existing.group = group;
                        existing.online = online;
                    } else if !name.is_empty() {
                        self.friends.push(FriendRow { name, group, online });
                    }
                }
                FriendNetEvent::Handled
            }
            Some("friend_refused") => FriendNetEvent::Handled,
            Some("friend_removed") => {
                if let Some(name) = parts.get(1).map(|s| decode_wire_token(s)) {
                    self.friends.retain(|f| f.name != name);
                    if self.selected.as_deref() == Some(name.as_str()) {
                        self.selected = None;
                    }
                }
                FriendNetEvent::Handled
            }
            Some("friend_online") => {
                let mut matched = false;
                if let Some(name) = parts.get(1).map(|s| decode_wire_token(s)) {
                    for f in &mut self.friends {
                        if f.name == name {
                            f.online = true;
                            matched = true;
                        }
                    }
                    for b in &mut self.brothers {
                        if b.name == name {
                            b.online = true;
                            matched = true;
                        }
                    }
                    for e in &mut self.enemies {
                        if e.name == name {
                            e.online = true;
                            matched = true;
                        }
                    }
                }
                if matched {
                    FriendNetEvent::FriendCameOnline
                } else {
                    FriendNetEvent::Handled
                }
            }
            Some("friend_offline") => {
                if let Some(name) = parts.get(1).map(|s| decode_wire_token(s)) {
                    for f in &mut self.friends {
                        if f.name == name {
                            f.online = false;
                        }
                    }
                    for b in &mut self.brothers {
                        if b.name == name {
                            b.online = false;
                        }
                    }
                    for e in &mut self.enemies {
                        if e.name == name {
                            e.online = false;
                        }
                    }
                }
                FriendNetEvent::Handled
            }
            Some("friend_invisible") => {
                self.invisible = parts.get(1).copied() == Some("1");
                FriendNetEvent::Handled
            }
            Some("friend_group_renamed") => {
                if let (Some(old_g), Some(new_g)) = (
                    parts.get(1).map(|s| decode_wire_token(s)),
                    parts.get(2).map(|s| decode_wire_token(s)),
                ) {
                    if let Some(slot) = self.groups.iter_mut().find(|g| **g == old_g) {
                        *slot = new_g.clone();
                    }
                    for f in &mut self.friends {
                        if f.group == old_g {
                            f.group = new_g.clone();
                        }
                    }
                    if self.collapsed_groups.remove(&old_g) {
                        self.collapsed_groups.insert(new_g);
                    }
                }
                FriendNetEvent::Handled
            }
            Some("friend_group_deleted") => {
                if let Some(grp) = parts.get(1).map(|s| decode_wire_token(s)) {
                    self.groups.retain(|g| *g != grp);
                    self.collapsed_groups.remove(&grp);
                    for f in &mut self.friends {
                        if f.group == grp {
                            f.group = DEFAULT_FRIEND_GROUP.to_string();
                        }
                    }
                }
                FriendNetEvent::Handled
            }
            Some("friend_moved") => {
                if let (Some(name), Some(grp)) = (
                    parts.get(1).map(|s| decode_wire_token(s)),
                    parts.get(2).map(|s| decode_wire_token(s)),
                ) {
                    if let Some(f) = self.friends.iter_mut().find(|f| f.name == name) {
                        f.group = grp;
                    }
                }
                FriendNetEvent::Handled
            }
            Some("enemy_added") => {
                if let Some(name) = parts.get(1).map(|s| decode_wire_token(s)) {
                    if !name.is_empty() && !self.enemies.iter().any(|e| e.name == name) {
                        self.enemies.push(SimpleRow { name, online: true, is_mate: false });
                    }
                }
                FriendNetEvent::Handled
            }
            Some("enemy_removed") => {
                if let Some(name) = parts.get(1).map(|s| decode_wire_token(s)) {
                    self.enemies.retain(|e| e.name != name);
                }
                FriendNetEvent::Handled
            }
            Some("blacklist_added") => {
                if let Some(name) = parts.get(1).map(|s| decode_wire_token(s)) {
                    self.friends.retain(|f| f.name != name);
                    if !name.is_empty() && !self.blacklist.contains(&name) {
                        self.blacklist.push(name);
                    }
                }
                FriendNetEvent::Handled
            }
            Some("blacklist_removed") => {
                if let Some(name) = parts.get(1).map(|s| decode_wire_token(s)) {
                    self.blacklist.retain(|n| *n != name);
                }
                FriendNetEvent::Handled
            }
            _ => FriendNetEvent::Ignored,
        }
    }

    /// Generates the server command for removing `name` from `unit`.
    pub fn delete_command_for(unit: FriendUnit, name: &str) -> Option<String> {
        let tok = wire_token(name);
        match unit {
            FriendUnit::Friend => Some(format!("friend_delete {tok}")),
            FriendUnit::Enemy => Some(format!("enemy_delete {tok}")),
            FriendUnit::Other => Some(format!("blacklist_remove {tok}")),
            FriendUnit::Brother => None,
        }
    }
}

// ---------------------------------------------------------------------------
// Bevy ECS Components & Spawn
// ---------------------------------------------------------------------------

#[derive(Component)]
pub struct FriendPanelRoot;

#[derive(Component, Clone, Copy)]
pub(crate) struct FriendUnitTab(FriendUnit);

#[derive(Component, Clone, Copy)]
pub(crate) struct FriendListSlot(usize);

#[derive(Component, Clone, Copy)]
pub(crate) struct FriendListBg(usize);

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FriendPanelBtn {
    Find,
    Close,
    ScrollUp,
    ScrollDown,
    Invisible,
}

#[derive(Component)]
pub(crate) struct FriendBtnFrames(Vec<Handle<Image>>);

#[derive(Component)]
pub(crate) struct FriendInviteRoot;

#[derive(Component)]
pub(crate) struct FriendInviteText;

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FriendInviteBtn {
    Accept,
    Refuse,
    Ignore,
}

#[derive(Component)]
pub(crate) struct FriendContextMenuRoot;

#[derive(Component, Clone, Copy)]
pub(crate) struct FriendContextMenuRow(usize);

#[derive(Component)]
pub(crate) struct FriendPromptRoot;

#[derive(Component)]
pub(crate) struct FriendPromptTitle;

#[derive(Component)]
pub(crate) struct FriendPromptInput;

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FriendPromptBtn {
    Ok,
    Cancel,
}

#[derive(Component)]
pub(crate) struct WhisperBoxRoot;

#[derive(Component)]
pub(crate) struct WhisperBoxTitle;

#[derive(Component, Clone, Copy)]
pub(crate) struct WhisperBoxLine(usize);

#[derive(Component)]
pub(crate) struct WhisperBoxInput;

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WhisperBoxBtn {
    Send,
    Close,
}

fn s(v: f32) -> f32 {
    (v * SCALE).round()
}

pub fn spawn_friend_ui(commands: &mut Commands, files: &Files, images: &mut Assets<Image>) {
    let top_img = load_spr_frames(files, images, SPR_TOP).into_iter().next().unwrap_or_default();
    let mid_img = load_spr_frames(files, images, SPR_MID).into_iter().next().unwrap_or_default();
    let tail_img = load_spr_frames(files, images, SPR_TAIL).into_iter().next().unwrap_or_default();
    let group_img = load_spr_frames(files, images, SPR_GROUP).into_iter().next().unwrap_or_default();
    let find_frames = load_spr_frames(files, images, SPR_FIND);
    let close_frames = load_spr_frames(files, images, SPR_CLOSE);
    let up_frames = load_spr_frames(files, images, SPR_SCROLL_UP);
    let down_frames = load_spr_frames(files, images, SPR_SCROLL_DOWN);
    let inv_frames = load_spr_frames(files, images, SPR_INVISIBLE);

    // 1. Main Friend Panel (`聊天主窗口.ini`), positioned cleanly below the minimap.
    commands
        .spawn((
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                right: Val::Px(4.0),
                top: Val::Px(PANEL_TOP_BELOW_MINIMAP),
                width: Val::Px(s(MAIN_W)),
                height: Val::Px(s(PANEL_H)),
                ..default()
            },
            GlobalZIndex(PANEL_LAYER),
            UiBlocker,
            UiSurface::new(UiSurfaceKind::FriendPanel, PANEL_LAYER),
            FriendPanelRoot,
        ))
        .with_children(|root| {
            // Top frame art (`好友QQ－上部分.spr`, 124 x 80: header "LIÊN LẠC" + 4 unit slots + ScrollUp strip).
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(0.0),
                    top: Val::Px(0.0),
                    width: Val::Px(s(MAIN_W)),
                    height: Val::Px(s(TOP_H)),
                    ..default()
                },
                ImageNode { image: top_img, ..default() },
            ));
            // Middle list art (`好友QQ－中部分.spr`, 120 x 14 per row, rows 0..VISIBLE_ROWS-1;
            // row VISIBLE_ROWS-1 sits on `TailImg` y=0..14).
            for i in 0..(VISIBLE_ROWS - 1) {
                root.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(s(2.0)),
                        top: Val::Px(s(TOP_H + i as f32 * MID_ROW_H)),
                        width: Val::Px(s(120.0)),
                        height: Val::Px(s(MID_ROW_H)),
                        ..default()
                    },
                    ImageNode { image: mid_img.clone(), ..default() },
                ));
            }
            // Bottom frame art (`好友QQ－下部分.spr`, 124 x 76).
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(0.0),
                    top: Val::Px(s(TAIL_Y)),
                    width: Val::Px(s(MAIN_W)),
                    height: Val::Px(s(TAIL_H)),
                    ..default()
                },
                ImageNode { image: tail_img, ..default() },
            ));

            // Buttons placed at exact `聊天主窗口.ini` pixel coordinates inside Top (80px) & Tail (76px).
            let mut spawn_spr_btn = |btn: FriendPanelBtn, left: f32, top: f32, w: f32, h: f32, frames: Vec<Handle<Image>>| {
                let first = frames.first().cloned().unwrap_or_default();
                root.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(s(left)),
                        top: Val::Px(s(top)),
                        width: Val::Px(s(w)),
                        height: Val::Px(s(h)),
                        ..default()
                    },
                    ImageNode { image: first, ..default() },
                    FriendBtnFrames(frames),
                    btn,
                ));
            };
            spawn_spr_btn(FriendPanelBtn::ScrollUp, 54.0, 67.0, 16.0, 10.0, up_frames);
            spawn_spr_btn(FriendPanelBtn::ScrollDown, 54.0, TAIL_Y + 16.0, 16.0, 10.0, down_frames);
            spawn_spr_btn(FriendPanelBtn::Invisible, 4.0, TAIL_Y + 30.0, 116.0, 18.0, inv_frames);
            spawn_spr_btn(FriendPanelBtn::Find, 4.0, TAIL_Y + 54.0, 44.0, 18.0, find_frames);
            spawn_spr_btn(FriendPanelBtn::Close, 76.0, TAIL_Y + 54.0, 44.0, 18.0, close_frames);

            // 10 MemberList / GroupBtn slots (`Top = 80 + i * 14`, last row sits on TailImg y=0..14).
            for i in 0..VISIBLE_ROWS {
                let y = TOP_H + i as f32 * MID_ROW_H;
                root.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(s(LIST_LEFT)),
                        top: Val::Px(s(y)),
                        width: Val::Px(s(LIST_W)),
                        height: Val::Px(s(MID_ROW_H)),
                        padding: UiRect::horizontal(Val::Px(4.0)),
                        align_items: AlignItems::Center,
                        overflow: Overflow::clip(),
                        ..default()
                    },
                    ImageNode {
                        image: group_img.clone(),
                        color: Color::NONE,
                        ..default()
                    },
                    BackgroundColor(Color::NONE),
                    FriendListBg(i),
                ))
                .with_children(|row| {
                    row.spawn((
                        BitmapText {
                            text: String::new(),
                            size: 13,
                            color: COLOR_ONLINE,
                            ..default()
                        },
                        FriendListSlot(i),
                    ));
                });
            }

            // 4 Unit tabs sitting transparently inside the 4 recessed dark slots of `好友QQ－上部分.spr`.
            for unit in FriendUnit::ALL {
                let (x, y, w, h) = unit.rect();
                root.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(s(x)),
                        top: Val::Px(s(y)),
                        width: Val::Px(s(w)),
                        height: Val::Px(s(h)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(Color::NONE),
                    BitmapText {
                        text: unit.label().into(),
                        size: 12,
                        color: COLOR_UNIT_TEXT,
                        border: Color::srgb_u8(23, 68, 0),
                        align: Align::Center,
                        ..default()
                    },
                    FriendUnitTab(unit),
                ));
            }
        });

    // 2. Incoming Friend Invite Prompt (`0x53a1c0`: "%s hy vọng cùng với Bạn trở thành hảo hữu").
    commands
        .spawn((
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                left: Val::Percent(50.0),
                top: Val::Px(130.0),
                margin: UiRect::left(Val::Px(-165.0)),
                width: Val::Px(330.0),
                padding: UiRect::all(Val::Px(10.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(8.0),
                border: UiRect::all(Val::Px(1.5)),
                ..default()
            },
            BackgroundColor(PANEL_BG),
            BorderColor::all(BORDER_GOLD),
            GlobalZIndex(UiLayer::POPUP),
            UiBlocker,
            UiSurface::new(UiSurfaceKind::FriendPopup, UiLayer::POPUP),
            FriendInviteRoot,
        ))
        .with_children(|box_| {
            box_.spawn((
                BitmapText {
                    text: String::new(),
                    size: 13,
                    color: COLOR_UNIT_SEL,
                    ..default()
                },
                FriendInviteText,
            ));
            box_.spawn(Node {
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceAround,
                column_gap: Val::Px(8.0),
                ..default()
            })
            .with_children(|row| {
                for (btn, label) in [
                    (FriendInviteBtn::Accept, "Đồng ý"),
                    (FriendInviteBtn::Refuse, "Cự tuyệt"),
                    (FriendInviteBtn::Ignore, "Xem nhẹ"),
                ] {
                    row.spawn((
                        Node {
                            padding: UiRect::axes(Val::Px(12.0), Val::Px(4.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.16, 0.14, 0.10, 0.95)),
                        BorderColor::all(BORDER_GOLD),
                        BitmapText {
                            text: label.into(),
                            size: 13,
                            color: COLOR_UNIT_TEXT,
                            ..default()
                        },
                        btn,
                    ));
                }
            });
        });

    // 3. Right-click Context Menu (max 11 rows: 3 for Member/Group, up to 11 for MoveGroup).
    commands
        .spawn((
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                min_width: Val::Px(148.0),
                padding: UiRect::all(Val::Px(4.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(2.0),
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(PANEL_BG),
            BorderColor::all(BORDER_GOLD),
            GlobalZIndex(UiLayer::POPUP),
            UiBlocker,
            UiSurface::new(UiSurfaceKind::FriendPopup, UiLayer::POPUP),
            FriendContextMenuRoot,
        ))
        .with_children(|menu| {
            for i in 0..11 {
                menu.spawn((
                    Node {
                        display: Display::None,
                        padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)),
                        ..default()
                    },
                    BackgroundColor(Color::NONE),
                    BitmapText {
                        text: String::new(),
                        size: 13,
                        color: COLOR_UNIT_TEXT,
                        ..default()
                    },
                    FriendContextMenuRow(i),
                ));
            }
        });

    // 4. Inline Text Input Prompt (Add Friend / Add Blacklist / New Group / Rename Group).
    commands
        .spawn((
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                left: Val::Percent(50.0),
                top: Val::Px(210.0),
                margin: UiRect::left(Val::Px(-145.0)),
                width: Val::Px(290.0),
                padding: UiRect::all(Val::Px(10.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(8.0),
                border: UiRect::all(Val::Px(1.5)),
                ..default()
            },
            BackgroundColor(PANEL_BG),
            BorderColor::all(BORDER_GOLD),
            GlobalZIndex(UiLayer::POPUP),
            UiBlocker,
            UiSurface::new(UiSurfaceKind::FriendPopup, UiLayer::POPUP),
            FriendPromptRoot,
        ))
        .with_children(|p| {
            p.spawn((
                BitmapText {
                    text: String::new(),
                    size: 13,
                    color: COLOR_UNIT_SEL,
                    ..default()
                },
                FriendPromptTitle,
            ));
            p.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Px(22.0),
                    padding: UiRect::axes(Val::Px(6.0), Val::Px(3.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    align_items: AlignItems::Center,
                    overflow: Overflow::clip(),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.02, 0.02, 0.02, 0.95)),
                BorderColor::all(BORDER_GOLD),
                BitmapText {
                    text: String::new(),
                    size: 13,
                    color: COLOR_SELECTED,
                    ..default()
                },
                FriendPromptInput,
            ));
            p.spawn(Node {
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceAround,
                ..default()
            })
            .with_children(|row| {
                for (btn, label) in [(FriendPromptBtn::Ok, "Đồng ý"), (FriendPromptBtn::Cancel, "Hủy")] {
                    row.spawn((
                        Node {
                            padding: UiRect::axes(Val::Px(14.0), Val::Px(4.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.16, 0.14, 0.10, 0.95)),
                        BorderColor::all(BORDER_GOLD),
                        BitmapText {
                            text: label.into(),
                            size: 13,
                            color: COLOR_UNIT_TEXT,
                            ..default()
                        },
                        btn,
                    ));
                }
            });
        });

    // 5. 1-on-1 Whisper Dialog (`你一句我一句聊天.ini`, 327 x 246, MaxLen=245).
    commands
        .spawn((
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                left: Val::Percent(50.0),
                top: Val::Px(190.0),
                margin: UiRect::left(Val::Px(-164.0)),
                width: Val::Px(340.0),
                padding: UiRect::all(Val::Px(8.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                border: UiRect::all(Val::Px(1.5)),
                ..default()
            },
            BackgroundColor(PANEL_BG),
            BorderColor::all(BORDER_GOLD),
            GlobalZIndex(UiLayer::POPUP),
            UiBlocker,
            UiSurface::new(UiSurfaceKind::WhisperWindow, UiLayer::POPUP),
            WhisperBoxRoot,
        ))
        .with_children(|w| {
            w.spawn(Node {
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|hdr| {
                hdr.spawn((
                    BitmapText {
                        text: String::new(),
                        size: 13,
                        color: COLOR_WHISPER_NAME,
                        ..default()
                    },
                    WhisperBoxTitle,
                ));
                hdr.spawn((
                    Node {
                        padding: UiRect::axes(Val::Px(8.0), Val::Px(2.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.22, 0.10, 0.10, 0.95)),
                    BorderColor::all(BORDER_GOLD),
                    BitmapText {
                        text: "X".into(),
                        size: 12,
                        color: COLOR_UNIT_SEL,
                        ..default()
                    },
                    WhisperBoxBtn::Close,
                ));
            });

            w.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Px(132.0),
                    padding: UiRect::all(Val::Px(5.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(2.0),
                    border: UiRect::all(Val::Px(1.0)),
                    overflow: Overflow::clip(),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.03, 0.03, 0.03, 0.95)),
                BorderColor::all(Color::srgba(0.50, 0.42, 0.25, 0.8)),
            ))
            .with_children(|log| {
                for i in 0..WHISPER_ROWS {
                    log.spawn((
                        BitmapText {
                            text: String::new(),
                            size: 12,
                            color: COLOR_WHISPER_PEER,
                            ..default()
                        },
                        WhisperBoxLine(i),
                    ));
                }
            });

            w.spawn(Node {
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(6.0),
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|foot| {
                foot.spawn((
                    Node {
                        flex_grow: 1.0,
                        height: Val::Px(24.0),
                        padding: UiRect::axes(Val::Px(6.0), Val::Px(4.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        align_items: AlignItems::Center,
                        overflow: Overflow::clip(),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.02, 0.02, 0.02, 0.95)),
                    BorderColor::all(BORDER_GOLD),
                    BitmapText {
                        text: String::new(),
                        size: 12,
                        color: COLOR_SELECTED,
                        ..default()
                    },
                    WhisperBoxInput,
                ));
                foot.spawn((
                    Node {
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.16, 0.14, 0.10, 0.95)),
                    BorderColor::all(BORDER_GOLD),
                    BitmapText {
                        text: "Phát đi".into(),
                        size: 12,
                        color: COLOR_UNIT_TEXT,
                        ..default()
                    },
                    WhisperBoxBtn::Send,
                ));
            });
        });
}

// ---------------------------------------------------------------------------
// Update (Input & Hotkey) + Sync (Rendering)
// ---------------------------------------------------------------------------

fn context_menu_items(state: &FriendState) -> Vec<(String, ContextAction)> {
    let Some(menu) = &state.context_menu else {
        return Vec::new();
    };
    match menu {
        FriendContextMenu::Member { name, unit, .. } => {
            let mut items = vec![("Gửi tin tức".into(), ContextAction::Whisper(name.clone()))];
            if let Some(cmd) = FriendState::delete_command_for(*unit, name) {
                items.push(("Lược bỏ".into(), ContextAction::SendCmd(cmd)));
            }
            if *unit == FriendUnit::Friend {
                items.push((
                    "Di động đến nhóm khác".into(),
                    ContextAction::OpenMoveGroup(name.clone()),
                ));
            }
            items
        }
        FriendContextMenu::Group { group, .. } => {
            let mut items = vec![("Nhóm mới lập".into(), ContextAction::OpenPrompt(PromptKind::NewGroup))];
            if group != DEFAULT_FRIEND_GROUP {
                items.push((
                    "Nhóm trùng tên".into(),
                    ContextAction::OpenPrompt(PromptKind::RenameGroup { old_name: group.clone() }),
                ));
                items.push((
                    "Lược bỏ nhóm".into(),
                    ContextAction::SendCmd(format!("friend_group_delete {}", wire_token(group))),
                ));
            }
            items
        }
        FriendContextMenu::MoveGroup { friend, .. } => {
            let mut targets = vec![DEFAULT_FRIEND_GROUP.to_string()];
            for g in &state.groups {
                if !targets.contains(g) {
                    targets.push(g.clone());
                }
            }
            targets
                .into_iter()
                .map(|grp| {
                    let cmd = format!("friend_move {} {}", wire_token(friend), wire_token(&grp));
                    (format!("-> {grp}"), ContextAction::SendCmd(cmd))
                })
                .collect()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ContextAction {
    Whisper(String),
    SendCmd(String),
    OpenMoveGroup(String),
    OpenPrompt(PromptKind),
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct FriendInputQueries<'w, 's> {
    panel_q: Query<'w, 's, (&'static ComputedNode, &'static UiGlobalTransform), With<FriendPanelRoot>>,
    unit_q: Query<'w, 's, (&'static FriendUnitTab, &'static ComputedNode, &'static UiGlobalTransform)>,
    row_q: Query<'w, 's, (&'static FriendListBg, &'static ComputedNode, &'static UiGlobalTransform)>,
    btn_q: Query<'w, 's, (&'static FriendPanelBtn, &'static ComputedNode, &'static UiGlobalTransform)>,
    inv_btn_q: Query<'w, 's, (&'static FriendInviteBtn, &'static ComputedNode, &'static UiGlobalTransform)>,
    ctx_row_q: Query<'w, 's, (&'static FriendContextMenuRow, &'static ComputedNode, &'static UiGlobalTransform)>,
    prompt_btn_q: Query<'w, 's, (&'static FriendPromptBtn, &'static ComputedNode, &'static UiGlobalTransform)>,
    whisper_btn_q: Query<'w, 's, (&'static WhisperBoxBtn, &'static ComputedNode, &'static UiGlobalTransform)>,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_friend_ui(
    f: Res<Form>,
    time: Res<Time>,
    hotkeys: crate::hotkeys::Hotkeys,
    mouse: Res<ButtonInput<MouseButton>>,
    mut wheel: MessageReader<MouseWheel>,
    mut kb: MessageReader<KeyboardInput>,
    mut pointer: ResMut<UiPointerState>,
    metrics: Res<UiLayoutMetrics>,
    net: Res<Net>,
    audio: Res<Audio>,
    mut actions: ResMut<crate::hud_ui::HudActions>,
    mut chat: ResMut<ChatState>,
    mut state: ResMut<FriendState>,
    q: FriendInputQueries,
) {
    if !f.in_game {
        kb.clear();
        wheel.clear();
        return;
    }

    // Toggle F6 or HUD `"Friend"` button.
    let hud_toggle = std::mem::take(&mut actions.toggle_friends);
    let key_toggle = !chat.typing
        && !state.blocks_keyboard()
        && pointer.active_modal.is_none()
        && hotkeys.pressed(crate::hotkeys::HotkeyAction::ToggleFriends);
    if hud_toggle || key_toggle {
        state.open = !state.open;
        state.context_menu = None;
        audio.play_ui(UiSound::WndOpenClose);
        if state.open && !state.synced {
            let _ = net.tx.send("friend_list".into());
        }
    }

    // Keyboard input for inline text prompt or 1-on-1 whisper dialog.
    if state.text_prompt.is_some() {
        for ev in kb.read().filter(|e| e.state.is_pressed()) {
            match &ev.logical_key {
                Key::Enter => {
                    if let Some(cmd) = state.text_prompt.as_ref().and_then(FriendTextPrompt::build_command) {
                        let _ = net.tx.send(cmd);
                    }
                    state.text_prompt = None;
                }
                Key::Backspace => {
                    if let Some(p) = state.text_prompt.as_mut() {
                        p.draft.pop();
                    }
                }
                _ => {
                    if let Some(p) = state.text_prompt.as_mut() {
                        for ch in ev.text.iter().flat_map(|t| t.chars()).filter(|c| !c.is_control()) {
                            if p.draft.chars().count() < 31 {
                                p.draft.push(ch);
                            }
                        }
                    }
                }
            }
        }
    } else if state.whisper_box.is_some() {
        for ev in kb.read().filter(|e| e.state.is_pressed()) {
            match &ev.logical_key {
                Key::Enter => {
                    if let Some(box_) = state.whisper_box.as_mut() {
                        let body = box_.draft.trim().to_string();
                        if !body.is_empty() {
                            let peer_tok = wire_token(&box_.peer);
                            let _ = net.tx.send(format!("say whisper {peer_tok} {body}"));
                            box_.draft.clear();
                        }
                    }
                }
                Key::Backspace => {
                    if let Some(box_) = state.whisper_box.as_mut() {
                        box_.draft.pop();
                    }
                }
                _ => {
                    if let Some(box_) = state.whisper_box.as_mut() {
                        for ch in ev.text.iter().flat_map(|t| t.chars()).filter(|c| !c.is_control()) {
                            if box_.draft.chars().count() < WHISPER_MAX_LEN {
                                box_.draft.push(ch);
                            }
                        }
                    }
                }
            }
        }
    } else {
        kb.clear();
    }

    let left_rel = mouse.just_released(MouseButton::Left);
    let right_rel = mouse.just_released(MouseButton::Right);
    let phys_cursor = pointer.cursor_phys;

    // 1. Handle popups (Invite / Context Menu / Prompt) at `UiSurfaceKind::FriendPopup`.
    if left_rel && pointer.allows_left(UiSurfaceKind::FriendPopup) {
        if let Some(pt) = phys_cursor {
            if let Some(req) = state.pending_invites.front().cloned() {
                for (btn, cn, tf) in &q.inv_btn_q {
                    if cn.size.x > 0.0 && cn.contains_point(*tf, pt) {
                        pointer.consume_left();
                        state.pending_invites.pop_front();
                        match btn {
                            FriendInviteBtn::Accept => {
                                let _ = net.tx.send(format!("friend_accept {}", wire_token(&req)));
                            }
                            FriendInviteBtn::Refuse => {
                                let _ = net.tx.send(format!("friend_refuse {}", wire_token(&req)));
                            }
                            FriendInviteBtn::Ignore => {}
                        }
                        audio.play_ui(UiSound::OverOutgameBtn);
                        return;
                    }
                }
            }
            if state.text_prompt.is_some() {
                for (btn, cn, tf) in &q.prompt_btn_q {
                    if cn.size.x > 0.0 && cn.contains_point(*tf, pt) {
                        pointer.consume_left();
                        if *btn == FriendPromptBtn::Ok {
                            if let Some(cmd) = state.text_prompt.as_ref().and_then(FriendTextPrompt::build_command) {
                                let _ = net.tx.send(cmd);
                            }
                        }
                        state.text_prompt = None;
                        audio.play_ui(UiSound::OverOutgameBtn);
                        return;
                    }
                }
            }
            if state.context_menu.is_some() {
                let items = context_menu_items(&state);
                for (row, cn, tf) in &q.ctx_row_q {
                    if cn.size.x > 0.0 && cn.contains_point(*tf, pt) {
                        if let Some((_, act)) = items.get(row.0) {
                            pointer.consume_left();
                            let pos = match &state.context_menu {
                                Some(FriendContextMenu::Member { pos, .. })
                                | Some(FriendContextMenu::Group { pos, .. })
                                | Some(FriendContextMenu::MoveGroup { pos, .. }) => *pos,
                                None => Vec2::ZERO,
                            };
                            match act.clone() {
                                ContextAction::Whisper(name) => {
                                    state.context_menu = None;
                                    state.open_whisper_for(&name, &mut chat);
                                }
                                ContextAction::SendCmd(cmd) => {
                                    state.context_menu = None;
                                    let _ = net.tx.send(cmd);
                                }
                                ContextAction::OpenMoveGroup(friend) => {
                                    state.context_menu = Some(FriendContextMenu::MoveGroup { friend, pos });
                                }
                                ContextAction::OpenPrompt(kind) => {
                                    state.context_menu = None;
                                    state.text_prompt = Some(FriendTextPrompt {
                                        kind,
                                        draft: String::new(),
                                    });
                                }
                            }
                            audio.play_ui(UiSound::OverOutgameBtn);
                            return;
                        }
                    }
                }
            }
        }
    }

    // 2. Handle 1-on-1 Whisper dialog buttons at `UiSurfaceKind::WhisperWindow`.
    if left_rel && state.whisper_box.is_some() && pointer.allows_left(UiSurfaceKind::WhisperWindow) {
        if let Some(pt) = phys_cursor {
            for (btn, cn, tf) in &q.whisper_btn_q {
                if cn.size.x > 0.0 && cn.contains_point(*tf, pt) {
                    pointer.consume_left();
                    match btn {
                        WhisperBoxBtn::Close => {
                            state.whisper_box = None;
                        }
                        WhisperBoxBtn::Send => {
                            if let Some(box_) = state.whisper_box.as_mut() {
                                let body = box_.draft.trim().to_string();
                                if !body.is_empty() {
                                    let peer_tok = wire_token(&box_.peer);
                                    let _ = net.tx.send(format!("say whisper {peer_tok} {body}"));
                                    box_.draft.clear();
                                }
                            }
                        }
                    }
                    audio.play_ui(UiSound::OverOutgameBtn);
                    return;
                }
            }
        }
    }

    // Dismiss context menu on click elsewhere.
    if (left_rel || right_rel) && state.context_menu.is_some() && !pointer.allows(UiSurfaceKind::FriendPopup) {
        state.context_menu = None;
    }

    // 3. Main Friend panel interactions.
    if !state.open {
        wheel.clear();
        return;
    }

    let notches: f32 = wheel
        .read()
        .map(|w| if w.unit == MouseScrollUnit::Line { w.y } else { w.y / 20.0 })
        .sum();
    if notches != 0.0 && pointer.allows(UiSurfaceKind::FriendPanel) {
        if let Some(pt) = phys_cursor {
            if q.panel_q.iter().any(|(cn, tf)| cn.contains_point(*tf, pt)) {
                state.scroll_by(if notches > 0.0 { -1 } else { 1 });
            }
        }
    }

    if !pointer.allows(UiSurfaceKind::FriendPanel) {
        return;
    }
    let Some(pt) = phys_cursor else {
        return;
    };

    if left_rel && pointer.allows_left(UiSurfaceKind::FriendPanel) {
        for (tab, cn, tf) in &q.unit_q {
            if cn.size.x > 0.0 && cn.contains_point(*tf, pt) {
                pointer.consume_left();
                state.select_unit(tab.0);
                audio.play_ui(UiSound::OverOutgameBtn);
                return;
            }
        }
        for (btn, cn, tf) in &q.btn_q {
            if cn.size.x > 0.0 && cn.contains_point(*tf, pt) {
                pointer.consume_left();
                match btn {
                    FriendPanelBtn::Close => {
                        state.open = false;
                        state.context_menu = None;
                        audio.play_ui(UiSound::WndOpenClose);
                    }
                    FriendPanelBtn::ScrollUp => {
                        state.scroll_by(-1);
                        audio.play_ui(UiSound::OverOutgameBtn);
                    }
                    FriendPanelBtn::ScrollDown => {
                        state.scroll_by(1);
                        audio.play_ui(UiSound::OverOutgameBtn);
                    }
                    FriendPanelBtn::Invisible => {
                        let next = !state.invisible;
                        state.invisible = next;
                        let _ = net.tx.send(format!("friend_invisible {}", if next { 1 } else { 0 }));
                        audio.play_ui(UiSound::OverOutgameBtn);
                    }
                    FriendPanelBtn::Find => {
                        let kind = if state.active_unit == FriendUnit::Other {
                            PromptKind::AddBlacklist
                        } else {
                            PromptKind::AddFriend
                        };
                        state.text_prompt = Some(FriendTextPrompt {
                            kind,
                            draft: String::new(),
                        });
                        audio.play_ui(UiSound::WndOpenClose);
                    }
                }
                return;
            }
        }

        let rows = state.visible_rows();
        for (slot, cn, tf) in &q.row_q {
            if cn.size.x > 0.0 && cn.contains_point(*tf, pt) {
                if let Some(entry) = rows.get(state.scroll + slot.0) {
                    pointer.consume_left();
                    match entry {
                        ListRow::Group { name, .. } => {
                            if !state.collapsed_groups.remove(name) {
                                state.collapsed_groups.insert(name.clone());
                            }
                            audio.play_ui(UiSound::OverOutgameBtn);
                        }
                        ListRow::Member { name, .. } => {
                            let now_s = time.elapsed_secs_f64();
                            let is_double = state
                                .last_click
                                .as_ref()
                                .is_some_and(|(prev, t)| prev == name && now_s - *t <= 0.40);
                            state.selected = Some(name.clone());
                            state.last_click = Some((name.clone(), now_s));
                            if is_double {
                                state.open_whisper_for(name, &mut chat);
                            } else {
                                chat.prefill_whisper(name);
                            }
                            audio.play_ui(UiSound::OverOutgameBtn);
                        }
                    }
                    return;
                }
            }
        }
    }

    if right_rel && pointer.allows_right(UiSurfaceKind::FriendPanel) {
        let rows = state.visible_rows();
        let logical = pointer
            .cursor_logical
            .unwrap_or(Vec2::new(metrics.win_w * 0.5, metrics.win_h * 0.5));
        let menu_pos = Vec2::new(
            logical.x.min((metrics.win_w - 165.0).max(4.0)),
            logical.y.min((metrics.win_h - 120.0).max(4.0)),
        );
        for (slot, cn, tf) in &q.row_q {
            if cn.size.x > 0.0 && cn.contains_point(*tf, pt) {
                if let Some(entry) = rows.get(state.scroll + slot.0) {
                    pointer.consume_right();
                    match entry {
                        ListRow::Group { name, .. } => {
                            state.context_menu = Some(FriendContextMenu::Group {
                                group: name.clone(),
                                pos: menu_pos,
                            });
                        }
                        ListRow::Member { name, unit, .. } => {
                            state.selected = Some(name.clone());
                            state.context_menu = Some(FriendContextMenu::Member {
                                name: name.clone(),
                                unit: *unit,
                                pos: menu_pos,
                            });
                        }
                    }
                    audio.play_ui(UiSound::OverOutgameBtn);
                    return;
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn sync_friend_ui(
    f: Res<Form>,
    pointer: Res<UiPointerState>,
    state: Res<FriendState>,
    mut panel_q: Query<&mut Node, With<FriendPanelRoot>>,
    mut unit_q: Query<
        (&FriendUnitTab, &ComputedNode, &UiGlobalTransform, &mut BitmapText),
        Without<FriendListSlot>,
    >,
    mut row_bg_q: Query<
        (&FriendListBg, &ComputedNode, &UiGlobalTransform, &mut BackgroundColor, &mut ImageNode),
        Without<FriendPanelBtn>,
    >,
    mut row_txt_q: Query<(&FriendListSlot, &mut BitmapText), Without<FriendUnitTab>>,
    mut btn_q: Query<
        (&FriendPanelBtn, &FriendBtnFrames, &ComputedNode, &UiGlobalTransform, &mut ImageNode),
        Without<FriendListBg>,
    >,
) {
    let phys_cursor = pointer.cursor_phys;

    for mut node in &mut panel_q {
        node.display = if f.in_game && state.open {
            Display::Flex
        } else {
            Display::None
        };
    }

    if f.in_game && state.open {
        let allow_panel_hover = pointer.allows(UiSurfaceKind::FriendPanel);
        for (tab, cn, tf, mut txt) in &mut unit_q {
            let sel = state.active_unit == tab.0;
            let hot = allow_panel_hover && phys_cursor.is_some_and(|pt| cn.contains_point(*tf, pt));
            txt.color = if sel {
                COLOR_UNIT_SEL
            } else if hot {
                COLOR_UNIT_OVER
            } else {
                COLOR_UNIT_TEXT
            };
            txt.border = if sel {
                Color::srgb_u8(255, 0, 0)
            } else {
                Color::srgb_u8(23, 68, 0)
            };
        }

        for (btn, frames, cn, tf, mut img) in &mut btn_q {
            let hot = allow_panel_hover && phys_cursor.is_some_and(|pt| cn.contains_point(*tf, pt));
            let frame_idx = match btn {
                FriendPanelBtn::Invisible => usize::from(state.invisible),
                _ => if hot && frames.0.len() > 2 { 2 } else { 0 },
            };
            if let Some(h) = frames.0.get(frame_idx).or_else(|| frames.0.first()) {
                img.image = h.clone();
            }
        }

        let rows = state.visible_rows();
        let mut hovered_slot = None;
        for (bg_slot, cn, tf, mut bg, mut img) in &mut row_bg_q {
            let hot = allow_panel_hover && phys_cursor.is_some_and(|pt| cn.contains_point(*tf, pt));
            if hot {
                hovered_slot = Some(bg_slot.0);
            }
            match rows.get(state.scroll + bg_slot.0) {
                Some(ListRow::Group { .. }) => {
                    img.color = Color::WHITE;
                    bg.0 = Color::NONE;
                }
                Some(ListRow::Member { name, .. }) if state.selected.as_deref() == Some(name.as_str()) => {
                    img.color = Color::NONE;
                    bg.0 = COLOR_SELECTED_BG;
                }
                Some(ListRow::Member { .. }) if hot => {
                    img.color = Color::NONE;
                    bg.0 = HOVER_BG;
                }
                _ => {
                    img.color = Color::NONE;
                    bg.0 = Color::NONE;
                }
            }
        }
        for (slot, mut txt) in &mut row_txt_q {
            let hot = hovered_slot == Some(slot.0);
            match rows.get(state.scroll + slot.0) {
                Some(ListRow::Group {
                    name,
                    online_count,
                    total_count,
                    collapsed,
                }) => {
                    let prefix = if *collapsed { "+" } else { "-" };
                    txt.text = format!("{prefix} {name} ({online_count}/{total_count})");
                    txt.color = if hot { COLOR_HIGHLIGHT } else { COLOR_GROUP_TEXT };
                }
                Some(ListRow::Member {
                    name,
                    online,
                    is_mate,
                    ..
                }) => {
                    let sel = state.selected.as_deref() == Some(name.as_str());
                    txt.text = if *is_mate {
                        format!("[Phu thê] {name}")
                    } else {
                        name.clone()
                    };
                    txt.color = member_color(*online, sel, hot);
                }
                None => {
                    txt.text.clear();
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn sync_friend_overlays(
    f: Res<Form>,
    pointer: Res<UiPointerState>,
    state: Res<FriendState>,
    mut invite_root_q: Query<
        &mut Node,
        (
            With<FriendInviteRoot>,
            Without<FriendContextMenuRoot>,
            Without<FriendContextMenuRow>,
            Without<FriendPromptRoot>,
            Without<WhisperBoxRoot>,
        ),
    >,
    mut invite_txt_q: Query<
        &mut BitmapText,
        (
            With<FriendInviteText>,
            Without<FriendContextMenuRow>,
            Without<FriendPromptTitle>,
            Without<FriendPromptInput>,
            Without<WhisperBoxTitle>,
            Without<WhisperBoxLine>,
            Without<WhisperBoxInput>,
        ),
    >,
    mut ctx_root_q: Query<
        &mut Node,
        (
            With<FriendContextMenuRoot>,
            Without<FriendInviteRoot>,
            Without<FriendContextMenuRow>,
            Without<FriendPromptRoot>,
            Without<WhisperBoxRoot>,
        ),
    >,
    mut ctx_row_q: Query<
        (&FriendContextMenuRow, &ComputedNode, &UiGlobalTransform, &mut Node, &mut BitmapText, &mut BackgroundColor),
        (
            Without<FriendInviteRoot>,
            Without<FriendContextMenuRoot>,
            Without<FriendPromptRoot>,
            Without<WhisperBoxRoot>,
            Without<FriendInviteText>,
            Without<FriendPromptTitle>,
            Without<FriendPromptInput>,
            Without<WhisperBoxTitle>,
            Without<WhisperBoxLine>,
            Without<WhisperBoxInput>,
        ),
    >,
    mut prompt_root_q: Query<
        &mut Node,
        (
            With<FriendPromptRoot>,
            Without<FriendInviteRoot>,
            Without<FriendContextMenuRoot>,
            Without<FriendContextMenuRow>,
            Without<WhisperBoxRoot>,
        ),
    >,
    mut prompt_title_q: Query<
        &mut BitmapText,
        (
            With<FriendPromptTitle>,
            Without<FriendInviteText>,
            Without<FriendContextMenuRow>,
            Without<FriendPromptInput>,
            Without<WhisperBoxTitle>,
            Without<WhisperBoxLine>,
            Without<WhisperBoxInput>,
        ),
    >,
    mut prompt_input_q: Query<
        &mut BitmapText,
        (
            With<FriendPromptInput>,
            Without<FriendInviteText>,
            Without<FriendContextMenuRow>,
            Without<FriendPromptTitle>,
            Without<WhisperBoxTitle>,
            Without<WhisperBoxLine>,
            Without<WhisperBoxInput>,
        ),
    >,
    mut whisper_root_q: Query<
        &mut Node,
        (
            With<WhisperBoxRoot>,
            Without<FriendInviteRoot>,
            Without<FriendContextMenuRoot>,
            Without<FriendContextMenuRow>,
            Without<FriendPromptRoot>,
        ),
    >,
    mut whisper_title_q: Query<
        &mut BitmapText,
        (
            With<WhisperBoxTitle>,
            Without<FriendInviteText>,
            Without<FriendContextMenuRow>,
            Without<FriendPromptTitle>,
            Without<FriendPromptInput>,
            Without<WhisperBoxLine>,
            Without<WhisperBoxInput>,
        ),
    >,
    mut whisper_line_q: Query<
        (&WhisperBoxLine, &mut BitmapText),
        (
            Without<FriendInviteText>,
            Without<FriendContextMenuRow>,
            Without<FriendPromptTitle>,
            Without<FriendPromptInput>,
            Without<WhisperBoxTitle>,
            Without<WhisperBoxInput>,
        ),
    >,
    mut whisper_input_q: Query<
        &mut BitmapText,
        (
            With<WhisperBoxInput>,
            Without<FriendInviteText>,
            Without<FriendContextMenuRow>,
            Without<FriendPromptTitle>,
            Without<FriendPromptInput>,
            Without<WhisperBoxTitle>,
            Without<WhisperBoxLine>,
        ),
    >,
) {
    let phys_cursor = pointer.cursor_phys;

    // Incoming Friend Invite Prompt.
    let show_invite = f.in_game && !state.pending_invites.is_empty();
    for mut node in &mut invite_root_q {
        node.display = if show_invite { Display::Flex } else { Display::None };
    }
    if let Some(req) = state.pending_invites.front() {
        for mut txt in &mut invite_txt_q {
            txt.text = format!("{req} hy vọng cùng với Bạn trở thành hảo hữu");
        }
    }

    // Context Menu.
    let ctx_items = if f.in_game { context_menu_items(&state) } else { Vec::new() };
    let show_ctx = !ctx_items.is_empty();
    for mut node in &mut ctx_root_q {
        node.display = if show_ctx { Display::Flex } else { Display::None };
        if let Some(
            FriendContextMenu::Member { pos, .. }
            | FriendContextMenu::Group { pos, .. }
            | FriendContextMenu::MoveGroup { pos, .. },
        ) = &state.context_menu
        {
            node.left = Val::Px(pos.x);
            node.top = Val::Px(pos.y);
        }
    }
    let allow_popup_hover = pointer.allows(UiSurfaceKind::FriendPopup);
    for (row, cn, tf, mut node, mut txt, mut bg) in &mut ctx_row_q {
        if let Some((label, _)) = ctx_items.get(row.0) {
            node.display = Display::Flex;
            txt.text = label.clone();
            let hot = allow_popup_hover && phys_cursor.is_some_and(|pt| cn.contains_point(*tf, pt));
            bg.0 = if hot { HOVER_BG } else { Color::NONE };
            txt.color = if hot { COLOR_UNIT_SEL } else { COLOR_UNIT_TEXT };
        } else {
            node.display = Display::None;
        }
    }

    // Inline Text Prompt.
    let show_prompt = f.in_game && state.text_prompt.is_some();
    for mut node in &mut prompt_root_q {
        node.display = if show_prompt { Display::Flex } else { Display::None };
    }
    if let Some(prompt) = &state.text_prompt {
        for mut t in &mut prompt_title_q {
            t.text = prompt.title();
        }
        for mut i in &mut prompt_input_q {
            i.text = format!("{}_", prompt.draft);
        }
    }

    // 1-on-1 Whisper Dialog (`你一句我一句聊天.ini`).
    let show_whisper = f.in_game && state.whisper_box.is_some();
    for mut node in &mut whisper_root_q {
        node.display = if show_whisper { Display::Flex } else { Display::None };
    }
    if let Some(box_) = &state.whisper_box {
        for mut t in &mut whisper_title_q {
            t.text = format!("Mật ngữ: {}", box_.peer);
        }
        for mut inp in &mut whisper_input_q {
            inp.text = format!("{}_", box_.draft);
        }
        let history = state
            .whisper_logs
            .get(&box_.peer)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let start = history.len().saturating_sub(WHISPER_ROWS);
        for (slot, mut line) in &mut whisper_line_q {
            if let Some((is_self, text)) = history.get(start + slot.0) {
                line.text = if *is_self {
                    format!("Bạn: {text}")
                } else {
                    format!("{}: {text}", box_.peer)
                };
                line.color = if *is_self {
                    COLOR_WHISPER_SELF
                } else {
                    COLOR_WHISPER_PEER
                };
            } else {
                line.text.clear();
            }
        }
    }
}

/// Loads `聊天主窗口.ini` to verify SHXT 2006 geometry & color definitions (used in tests).
#[cfg(test)]
fn load_friend_ini(files: &Files) -> Ini {
    Ini::load(files, "聊天主窗口")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friend_sync_online_offline_audio_and_colors_729() {
        let mut st = FriendState::default();
        assert_eq!(st.handle_line("friend_sync_begin 0"), FriendNetEvent::Handled);
        assert_eq!(st.handle_line("friend_group Chi_Cot"), FriendNetEvent::Handled);
        assert_eq!(st.handle_line("friend_entry friend Bob Chi_Cot 0"), FriendNetEvent::Handled);
        assert_eq!(st.handle_line("friend_entry brother Tieu_De - 1"), FriendNetEvent::Handled);
        assert_eq!(st.handle_line("friend_entry mate Nu_Hiep - 0"), FriendNetEvent::Handled);
        assert_eq!(st.handle_line("friend_entry enemy Ac_Nhan - 1"), FriendNetEvent::Handled);
        assert_eq!(st.handle_line("friend_entry blacklist Spammer - 0"), FriendNetEvent::Handled);
        assert_eq!(st.handle_line("friend_sync_end"), FriendNetEvent::Handled);

        assert!(st.synced);
        assert!(!st.invisible);
        assert_eq!(st.groups, vec!["Chi Cot"]);
        assert!(st.is_friend("Bob"));
        assert!(st.is_blacklisted("Spammer"));

        // Online/offline colors match `聊天主窗口.ini`: `(255,255,0)` vs `(0,135,133)`.
        assert_eq!(member_color(true, false, false), Color::srgb_u8(255, 255, 0));
        assert_eq!(member_color(false, false, false), Color::srgb_u8(0, 135, 133));

        // Friend coming online triggers `FriendCameOnline` (plays `UiSound::FriendOnline`).
        assert_eq!(st.handle_line("friend_online Bob"), FriendNetEvent::FriendCameOnline);
        assert!(st.friends[0].online);
        assert_eq!(st.handle_line("friend_offline Bob"), FriendNetEvent::Handled);
        assert!(!st.friends[0].online);
    }

    #[test]
    fn friend_tabs_groups_move_and_context_menu_commands_729() {
        let mut st = FriendState::default();
        st.handle_line("friend_sync_begin 0");
        st.handle_line("friend_group HuynhDe");
        st.handle_line("friend_entry friend Alice Hảo_hữu 1");
        st.handle_line("friend_entry friend Bob HuynhDe 0");
        st.handle_line("friend_entry brother TieuDe - 1");
        st.handle_line("friend_entry enemy AcNhan - 0");
        st.handle_line("friend_entry blacklist Troll - 0");
        st.handle_line("friend_sync_end");

        // Tab 0: Friend (shows default group + Alice, then custom group + Bob).
        let friend_rows = st.visible_rows();
        assert_eq!(friend_rows.len(), 4);
        assert!(matches!(&friend_rows[0], ListRow::Group { name, online_count: 1, total_count: 1, .. } if name == DEFAULT_FRIEND_GROUP));
        assert!(matches!(&friend_rows[1], ListRow::Member { name, online: true, .. } if name == "Alice"));

        // Tab 1..3: Brother / Enemy / Other (Blacklist).
        st.select_unit(FriendUnit::Brother);
        assert_eq!(st.visible_rows().len(), 1);
        st.select_unit(FriendUnit::Enemy);
        assert_eq!(st.visible_rows().len(), 1);
        st.select_unit(FriendUnit::Other);
        assert_eq!(st.visible_rows().len(), 1);

        // Group rename / move / delete server events keep state consistent.
        st.handle_line("friend_moved Alice HuynhDe");
        assert_eq!(st.friends[0].group, "HuynhDe");
        st.handle_line("friend_group_renamed HuynhDe ChiCot");
        assert_eq!(st.groups, vec!["ChiCot"]);
        assert_eq!(st.friends[0].group, "ChiCot");
        st.handle_line("friend_group_deleted ChiCot");
        assert!(st.groups.is_empty());
        assert_eq!(st.friends[0].group, DEFAULT_FRIEND_GROUP);

        // Right-click menu actions & delete commands.
        assert_eq!(FriendState::delete_command_for(FriendUnit::Friend, "Alice"), Some("friend_delete Alice".into()));
        assert_eq!(FriendState::delete_command_for(FriendUnit::Enemy, "AcNhan"), Some("enemy_delete AcNhan".into()));
        assert_eq!(FriendState::delete_command_for(FriendUnit::Other, "Troll"), Some("blacklist_remove Troll".into()));
        assert_eq!(FriendState::delete_command_for(FriendUnit::Brother, "TieuDe"), None);
    }

    #[test]
    fn friend_invite_prompt_and_whisper_dialog_729() {
        let mut st = FriendState::default();
        let mut chat = ChatState::default();

        // Incoming invite queues into `pending_invites`.
        st.handle_line("friend_invited NguoiMoi");
        assert_eq!(st.pending_invites.front().map(String::as_str), Some("NguoiMoi"));
        st.handle_line("friend_added NguoiMoi Hảo_hữu 1");
        assert!(st.pending_invites.is_empty());
        assert!(st.is_friend("NguoiMoi"));

        // Prompt command builders.
        let p_add = FriendTextPrompt { kind: PromptKind::AddFriend, draft: "Bob".into() };
        assert_eq!(p_add.build_command(), Some("friend_invite Bob".into()));
        let p_bl = FriendTextPrompt { kind: PromptKind::AddBlacklist, draft: "Spam".into() };
        assert_eq!(p_bl.build_command(), Some("blacklist_add Spam".into()));
        let p_grp = FriendTextPrompt { kind: PromptKind::NewGroup, draft: "Chi Cot".into() };
        assert_eq!(p_grp.build_command(), Some("friend_group_add Chi_Cot".into()));
        let p_ren = FriendTextPrompt {
            kind: PromptKind::RenameGroup { old_name: "Chi Cot".into() },
            draft: "Huynh De".into(),
        };
        assert_eq!(p_ren.build_command(), Some("friend_group_rename Chi_Cot Huynh_De".into()));

        // Opening 1-on-1 whisper dialog prefills `/<peer> ` and stores incoming/outgoing history.
        st.open_whisper_for("Bob", &mut chat);
        assert_eq!(chat.draft, "/Bob ");
        assert!(chat.typing);
        assert_eq!(st.whisper_box.as_ref().map(|w| w.peer.as_str()), Some("Bob"));
        st.record_whisper("->Bob", "Xin chao");
        st.record_whisper("Bob", "Chao lai");
        assert_eq!(
            st.whisper_logs["Bob"],
            vec![(true, "Xin chao".into()), (false, "Chao lai".into())]
        );
    }

    #[test]
    #[cfg_attr(no_client_data, ignore = "cần data/client")]
    fn loads_shxt_friend_window_ini_and_spr_assets_729() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/client");
        if !root.is_dir() {
            return;
        }
        let files = Files::scan(&root);
        let ini = load_friend_ini(&files);
        assert_eq!(ini.color("MemberList", "Color"), COLOR_ONLINE);
        assert_eq!(ini.color("MemberList", "OfflineColor"), COLOR_OFFLINE);
        let spr_size = |p: &str| {
            let sp = files.spr(p).unwrap_or_else(|| panic!("missing SHXT Friend asset: {p}"));
            (sp.width, sp.height)
        };
        assert_eq!(spr_size(SPR_TOP), (124, 80));
        assert_eq!(spr_size(SPR_TAIL), (124, 76));
        assert_eq!(spr_size(SPR_MID), (120, 14));
        assert!(PANEL_TOP_BELOW_MINIMAP >= 180.0, "Friend panel must sit cleanly below minimap");
        for (unit, sec) in [
            (FriendUnit::Friend, "UnitBtnFriend"),
            (FriendUnit::Brother, "UnitBtnBrother"),
            (FriendUnit::Enemy, "UnitBtnEnemy"),
            (FriendUnit::Other, "UnitBtnOther"),
        ] {
            let r = ini.rect(sec);
            assert_eq!(unit.rect(), (r.x, r.y, r.w, r.h), "{sec} rect mismatch");
        }
        for spr in [SPR_TOP, SPR_MID, SPR_TAIL, SPR_GROUP, SPR_FIND, SPR_CLOSE, SPR_SCROLL_UP, SPR_SCROLL_DOWN, SPR_INVISIBLE] {
            assert!(files.spr(spr).is_some(), "missing SHXT Friend asset: {spr}");
        }
    }
}
