//! Quest Guide & Task Journal window (`F12`), matching JX Online `KUiTaskNote`
//! (`Ui/ui3/任务记事.ini` and its `System`/`Personal` sub-pages).

use std::collections::{HashMap, HashSet};

use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::prelude::*;

use crate::audio::{Audio, UiSound};
use crate::bitmap_font::BitmapText;
use crate::dialog_ui::DialogState;
use crate::files::Files;
use crate::hud_ui::{
    HudActions, UiBlocker, BG_CLOSE, BG_PANEL, BORDER_GOLD, TEXT_GOLD, TEXT_MUTED,
};
use crate::ui::{load_spr_frame, load_spr_frames, Ini, Rect4};
use crate::ui_manager::{UiLayer, UiPointerState, UiSurface, UiSurfaceKind};
use crate::Form;

const TEXT_JADE: Color = Color::srgb_u8(140, 228, 168);
const TEXT_AMBER: Color = Color::srgb_u8(255, 206, 92);
const TEXT_CYAN: Color = Color::srgb_u8(126, 214, 245);

// Võ Tâm v132 (`KUiTaskNote`) docked tracker palette, converted from JX inverted alpha (32 - a) / 32.
const TRK_BODY_BG: Color = Color::srgba_u8(8, 16, 16, 110);
const TRK_HEADER_BG: Color = Color::srgba_u8(17, 32, 32, 160);
const TRK_DIVIDER: Color = Color::srgba_u8(178, 141, 80, 168);
const TRK_ROW_SECTION_BG: Color = Color::srgba_u8(38, 36, 19, 96);
const TRK_TEXT_CREAM: Color = Color::srgb_u8(247, 242, 219);
const TRK_TEXT_GOLD: Color = Color::srgb_u8(255, 212, 122);
const TRK_TEXT_JADE: Color = Color::srgb_u8(134, 239, 212);
const TRK_TEXT_MUTED: Color = Color::srgb_u8(184, 200, 190);
const TRK_BTN_BG: Color = Color::srgba_u8(13, 85, 76, 192);
const TRK_BTN_BG_HOVER: Color = Color::srgba_u8(57, 138, 121, 224);
const TRK_BTN_BORDER: Color = Color::srgb_u8(88, 141, 126);
const TRK_BTN_BORDER_HOVER: Color = Color::srgb_u8(255, 212, 122);
const TRK_SCROLL_TRACK: Color = Color::srgba_u8(5, 6, 5, 168);
const TRK_SCROLL_THUMB: Color = Color::srgb_u8(201, 175, 120);
const TRK_NPC_COLOR: Color = Color::srgb_u8(255, 224, 102);
const TRK_COORD_COLOR: Color = Color::srgb_u8(102, 255, 148);

const TRK_HEADER_H: f32 = 26.0;
const TRK_PILL_W: f32 = 46.0;
const TRK_PILL_H: f32 = 26.0;
const TRK_SCROLL_W: f32 = 16.0;
const TRK_SCROLL_STEP: f32 = 20.0;
const TRK_DEFAULT_TOP: f32 = 154.0;
const TRK_FONT_BODY: f32 = 11.5;
const TRK_FONT_TITLE: f32 = 12.0;

const SHENXINGFU_GENRE: u8 = 6;
const SHENXINGFU_DETAIL: u16 = 1;
const SHENXINGFU_PARTICULAR: u16 = 1266;
const TP_COOLDOWN_MS: u64 = 900;

const INI_MAIN: &str = "任务记事";
const INI_SYSTEM: &str = "任务记事-系统任务分页";
const INI_PERSONAL: &str = "任务记事-个人记事分页";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QuestTab {
    Bulletin,
    #[default]
    System,
    Personal,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrackerMode {
    /// Active / ready quests only (no completed quests, no under-level locked sect quests).
    #[default]
    Track,
    /// Full journal entries (all eligible quests including completed + personal notes).
    Journal,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrackerTab {
    /// Quests currently in progress (active steps, ongoing Dã Tẩu / Long Ngũ).
    #[default]
    Active,
    /// Quests not yet accepted (ready to start or eligible non-level locked).
    Available,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TeleportChoice {
    pub choice_idx: usize,
    pub label: String,
    pub local_coord: Option<(i32, i32)>,
}

#[derive(Clone, Debug)]
pub struct TeleportChoicePopup {
    pub quest_title: String,
    pub use_teleport: bool,
    pub choices: Vec<TeleportChoice>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientQuestEntry {
    pub status: String,
    pub title: String,
    pub location: String,
    pub desc: String,
}

#[derive(Resource)]
pub struct QuestJournalState {
    pub open: bool,
    pub tab: QuestTab,
    pub scroll_y: f32,
    pub entries: Vec<ClientQuestEntry>,
    pub notes: Vec<String>,
    pub incoming_entries: Vec<ClientQuestEntry>,
    pub incoming_notes: Vec<String>,
    pub dirty: bool,
    // Docked mini tracker state (Võ Tâm v132 `KUiTaskNote`)
    pub tracker_collapsed: bool,
    pub tracker_mode: TrackerMode,
    pub tracker_tab: TrackerTab,
    pub tracker_scroll_y: f32,
    pub tracker_last_map: String,
    pub tracker_has_shf: bool,
    pub last_tp_at: Option<std::time::Instant>,
    pub collapsed_quests: HashSet<String>,
    pub coord_cycle_idx: HashMap<String, usize>,
    pub tp_popup: Option<TeleportChoicePopup>,
    pub tracker_dirty: bool,
    pub tracker_aux_dirty: bool,
}

impl Default for QuestJournalState {
    fn default() -> Self {
        Self {
            open: false,
            tab: QuestTab::default(),
            scroll_y: 0.0,
            entries: Vec::new(),
            notes: Vec::new(),
            incoming_entries: Vec::new(),
            incoming_notes: Vec::new(),
            dirty: false,
            tracker_collapsed: false,
            tracker_mode: TrackerMode::default(),
            tracker_tab: TrackerTab::default(),
            tracker_scroll_y: 0.0,
            tracker_last_map: String::new(),
            tracker_has_shf: false,
            last_tp_at: None,
            collapsed_quests: HashSet::new(),
            coord_cycle_idx: HashMap::new(),
            tp_popup: None,
            tracker_dirty: true,
            tracker_aux_dirty: true,
        }
    }
}

/// Returns true when the player carries Thần Hành Phù `(6, 1, 1266)` in their bag.
pub fn has_shenxingfu(inv: &crate::inv_ui::InventoryState) -> bool {
    inv.bag.iter().any(|i| {
        i.genre == SHENXINGFU_GENRE
            && i.detail == SHENXINGFU_DETAIL
            && i.particular == SHENXINGFU_PARTICULAR
    })
}

/// Parse any `(x, y)` or `(x / y)` coordinate pair (with `x > 0 && y > 0`) from text.
/// Used only to decide whether to show the `Thần Hành` button; destination is resolved server-side.
pub fn extract_any_coord(text: &str) -> Option<(i32, i32)> {
    let mut from = 0;
    while let Some(open_off) = text[from..].find('(') {
        let start = from + open_off + 1;
        let Some(close_off) = text[start..].find(')') else {
            break;
        };
        let inner = text[start..start + close_off].trim();
        let mut parts = inner.split(['/', ',']);
        if let (Some(xs), Some(ys), None) = (parts.next(), parts.next(), parts.next()) {
            if let (Ok(x), Ok(y)) = (xs.trim().parse::<i32>(), ys.trim().parse::<i32>()) {
                if x > 0 && y > 0 {
                    return Some((x, y));
                }
            }
        }
        from = start;
    }
    None
}

/// Hide sect quests (`Nhiệm vụ <Phái> cấp ...`) while the player does not yet meet their level.
/// Keeps level-90 non-level `locked` conditions (e.g. repute / leave sect) visible.
pub fn is_hidden_locked_sect_quest(q: &ClientQuestEntry) -> bool {
    q.status == "locked"
        && q.title.starts_with("Nhiệm vụ ")
        && q.desc.starts_with("Cần đạt cấp ")
}

/// Returns true if a quest belongs to the "Đang làm" tab rather than "Chưa nhận".
pub fn is_in_progress_quest(q: &ClientQuestEntry) -> bool {
    if q.status == "active" {
        return true;
    }
    q.status == "ready"
        && (q.title.starts_with("Nhiệm vụ Dã Tẩu")
            || (q.title.starts_with("Sơ nhập Long Ngũ")
                && !q.title.contains("Nhận nhiệm vụ Sơ nhập")))
}

/// Filter entries visible in the docked tracker for the given mode.
pub fn visible_tracker_entries<'a>(
    entries: &'a [ClientQuestEntry],
    mode: TrackerMode,
) -> Vec<&'a ClientQuestEntry> {
    entries
        .iter()
        .filter(|q| !is_hidden_locked_sect_quest(q))
        .filter(|q| match mode {
            TrackerMode::Track => q.status != "done",
            TrackerMode::Journal => true,
        })
        .collect()
}

/// Filter entries visible in the docked tracker for the given mode and active/available tab.
pub fn visible_tracker_entries_for_tab<'a>(
    entries: &'a [ClientQuestEntry],
    mode: TrackerMode,
    tab: TrackerTab,
) -> Vec<&'a ClientQuestEntry> {
    let base = visible_tracker_entries(entries, mode);
    if mode == TrackerMode::Journal {
        return base;
    }
    base.into_iter()
        .filter(|q| match tab {
            TrackerTab::Active => is_in_progress_quest(q),
            TrackerTab::Available => !is_in_progress_quest(q),
        })
        .collect()
}

/// Parse `" · "`-separated destination choices (e.g. Hệ Kim: Thiếu Lâm · Thiên Vương Bang).
pub fn extract_teleport_choices(location: &str, current_map_name: &str) -> Vec<TeleportChoice> {
    location
        .split(" · ")
        .enumerate()
        .filter_map(|(idx, seg)| {
            let (x, y) = extract_any_coord(seg)?;
            let trimmed = seg.trim();
            let label = match trimmed.split_once(':') {
                Some((prefix, _)) if !prefix.trim().is_empty() => {
                    format!("{} ({x}, {y})", prefix.trim())
                }
                _ => trimmed.to_string(),
            };
            Some(TeleportChoice {
                choice_idx: idx,
                label,
                local_coord: extract_coord_for_map(seg, current_map_name),
            })
        })
        .collect()
}

/// Extract NPC / target names from a formatted quest `location` line for highlighting.
pub fn extract_npc_highlights(location: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut push_unique = |raw: &str| {
        let mut s = raw.trim().trim_end_matches(['.', ',', ';']).trim();
        if let Some((before_paren, _)) = s.split_once('(') {
            s = before_paren.trim();
        }
        if s.chars().count() < 2
            || s.starts_with("Cửa vào")
            || s.starts_with("Đi từ")
            || s.eq_ignore_ascii_case("Bãi quái")
        {
            return;
        }
        if !out.iter().any(|e: &String| e.eq_ignore_ascii_case(s)) {
            out.push(s.to_string());
        }
    };

    for seg in location.split(" · ") {
        let seg = seg.trim();
        if let Some((_, after)) = seg.split_once("gặp ") {
            push_unique(after);
        } else if let Some((prefix, _)) = seg.split_once(" — ") {
            push_unique(prefix);
        } else if let Some((prefix, _)) = seg.split_once(" - ") {
            push_unique(prefix);
        } else if let Some((prefix, _)) = seg.split_once(':') {
            push_unique(prefix);
        }
    }
    out
}

/// Build `BitmapText.spans` coloring NPC names in gold and `(x, y)` coords in green.
/// Slash-separated pairs `(x/y)` are only treated as coords when both numbers are `>= 50`
/// so progress counters like `(0/10)` or `(3/7)` keep their base color.
pub fn compute_highlight_spans(
    wrapped_text: &str,
    base_color: Color,
    npc_names: &[String],
    color_coords: bool,
) -> Vec<(usize, Color)> {
    let chars: Vec<char> = wrapped_text.chars().collect();
    if chars.is_empty() {
        return Vec::new();
    }
    let flat_lower: Vec<char> = chars
        .iter()
        .map(|&c| {
            if c == '\n' {
                ' '
            } else {
                c.to_lowercase().next().unwrap_or(c)
            }
        })
        .collect();
    let mut colors = vec![base_color; chars.len()];

    for name in npc_names {
        let needle: Vec<char> = name
            .chars()
            .map(|c| c.to_lowercase().next().unwrap_or(c))
            .collect();
        if needle.is_empty() || needle.len() > flat_lower.len() {
            continue;
        }
        let mut i = 0;
        while i + needle.len() <= flat_lower.len() {
            if flat_lower[i..i + needle.len()] == needle[..] {
                for slot in &mut colors[i..i + needle.len()] {
                    *slot = TRK_NPC_COLOR;
                }
                i += needle.len();
            } else {
                i += 1;
            }
        }
    }

    if color_coords {
        let mut i = 0;
        while i < chars.len() {
            if chars[i] == '(' {
                if let Some(close_rel) = chars[i + 1..].iter().position(|&c| c == ')') {
                    let close = i + 1 + close_rel;
                    let inner: String = chars[i + 1..close]
                        .iter()
                        .map(|&c| if c == '\n' { ' ' } else { c })
                        .collect();
                    let is_coord = if let Some((a, b)) = inner.split_once(',') {
                        match (a.trim().parse::<i32>(), b.trim().parse::<i32>()) {
                            (Ok(x), Ok(y)) => x > 0 && y > 0,
                            _ => false,
                        }
                    } else if let Some((a, b)) = inner.split_once('/') {
                        match (a.trim().parse::<i32>(), b.trim().parse::<i32>()) {
                            (Ok(x), Ok(y)) => x >= 50 && y >= 50,
                            _ => false,
                        }
                    } else {
                        false
                    };
                    if is_coord {
                        for slot in &mut colors[i..=close] {
                            *slot = TRK_COORD_COLOR;
                        }
                        i = close + 1;
                        continue;
                    }
                }
            }
            i += 1;
        }
    }

    let mut spans = Vec::new();
    let mut cur = base_color;
    for (idx, &col) in colors.iter().enumerate() {
        if col != cur {
            spans.push((idx, col));
            cur = col;
        }
    }
    spans
}

fn highlighted_bitmap_text(
    text: &str,
    px: f32,
    wrap_px: f32,
    base_color: Color,
    npc_names: &[String],
) -> BitmapText {
    let size = px.round() as u32;
    let drawn = [12u32, 14, 16, 17, 18]
        .into_iter()
        .min_by_key(|s| s.abs_diff(size))
        .unwrap_or(size);
    let cols = ((wrap_px / (drawn as f32 / 2.0)) as usize).max(2);
    let wrapped = crate::bitmap_font::wrap_words(text, cols).join("\n");
    let spans = compute_highlight_spans(&wrapped, base_color, npc_names, true);
    BitmapText {
        text: wrapped,
        size,
        color: base_color,
        spans,
        columns: None,
        ..default()
    }
}

/// Toggle expand/collapse for a single quest card by title.
pub fn toggle_card_collapse(state: &mut QuestJournalState, title: &str) {
    if !state.collapsed_quests.remove(title) {
        state.collapsed_quests.insert(title.to_string());
    }
    state.tracker_dirty = true;
}

/// Parse all `(x, y)` or `(x / y)` coordinates belonging to `current_map_name`, matching Võ Tâm `0x46e6e0`
/// and extending it to collect comma/semicolon-separated coordinate lists.
pub fn extract_all_coords_for_map(text: &str, current_map_name: &str) -> Vec<(i32, i32)> {
    let map_name = current_map_name.trim();
    if map_name.is_empty() {
        return Vec::new();
    }
    let text_low = text.to_lowercase();
    let map_low = map_name.to_lowercase();
    let mut out = Vec::new();
    let mut search_from = 0;
    let parse_pair = |inner: &str| -> Option<(i32, i32)> {
        let mut parts = inner.split(['/', ',']);
        if let (Some(xs), Some(ys), None) = (parts.next(), parts.next(), parts.next()) {
            if let (Ok(x), Ok(y)) = (xs.trim().parse::<i32>(), ys.trim().parse::<i32>()) {
                if x > 0 && y > 0 {
                    return Some((x, y));
                }
            }
        }
        None
    };
    while let Some(rel_idx) = text_low[search_from..].find(&map_low) {
        let map_end = search_from + rel_idx + map_low.len();
        let mut cursor = &text[map_end..];
        let mut found_first = false;
        // Allow parenthesized map qualifiers like `(Thiên Vương)` or `(Tầng 3)` right after map name.
        loop {
            let skipped = cursor.trim_start_matches(|c: char| {
                c.is_whitespace() || c == ':' || c == '-' || c == '—' || c == '·'
            });
            let Some(rest) = skipped.strip_prefix('(') else {
                break;
            };
            let Some(close_off) = rest.find(')') else {
                break;
            };
            let inner = rest[..close_off].trim();
            if let Some(coord) = parse_pair(inner) {
                if !out.contains(&coord) {
                    out.push(coord);
                }
                cursor = &rest[close_off + 1..];
                found_first = true;
                break;
            }
            cursor = &rest[close_off + 1..];
        }
        if found_first {
            // Collect subsequent consecutive `(x, y)` pairs separated by whitespace, `,`, or `;`.
            loop {
                let skipped = cursor.trim_start_matches(|c: char| {
                    c.is_whitespace() || c == ',' || c == ';'
                });
                let Some(rest) = skipped.strip_prefix('(') else {
                    break;
                };
                let Some(close_off) = rest.find(')') else {
                    break;
                };
                let inner = rest[..close_off].trim();
                let Some(coord) = parse_pair(inner) else {
                    break;
                };
                if !out.contains(&coord) {
                    out.push(coord);
                }
                cursor = &rest[close_off + 1..];
            }
        }
        search_from = map_end;
    }
    out
}

/// Parse the first `(x, y)` or `(x / y)` coordinate belonging to `current_map_name`, matching Võ Tâm `0x46e6e0`.
pub fn extract_coord_for_map(text: &str, current_map_name: &str) -> Option<(i32, i32)> {
    extract_all_coords_for_map(text, current_map_name)
        .into_iter()
        .next()
}

fn tracker_width(win_w: f32) -> f32 {
    let preset_font: f32 = if win_w <= 820.0 {
        12.0
    } else if win_w <= 1040.0 {
        14.0
    } else if win_w <= 1320.0 {
        16.0
    } else if win_w <= 1640.0 {
        17.0
    } else {
        18.0
    };
    let half_char = ((preset_font + 1.0) * 0.5).floor();
    (win_w / 3.0).min(half_char * 32.0 + 35.0).clamp(220.0, 290.0)
}

fn tracker_max_body_h(win_h: f32) -> f32 {
    ((win_h - 271.0).min(358.0) - (TRK_HEADER_H + 8.0)).max(84.0)
}

fn tracker_category_color(status: &str) -> Color {
    match status {
        "done" => TRK_TEXT_JADE,
        "locked" => TRK_TEXT_MUTED,
        _ => TRK_TEXT_GOLD,
    }
}

impl QuestJournalState {
    pub fn push_incoming_quest(&mut self, rest: &str) {
        let mut parts = rest.splitn(4, '|');
        let status = parts.next().unwrap_or("ready").trim().to_string();
        let title = parts.next().unwrap_or("").trim().to_string();
        let location = parts.next().unwrap_or("").trim().to_string();
        let desc = parts.next().unwrap_or("").trim().to_string();
        if !title.is_empty() {
            self.incoming_entries.push(ClientQuestEntry {
                status,
                title,
                location,
                desc,
            });
        }
    }

    pub fn push_incoming_note(&mut self, rest: &str) {
        let s = rest.trim();
        if !s.is_empty() {
            self.incoming_notes.push(s.to_string());
        }
    }

    pub fn commit_incoming(&mut self) {
        let next_entries = std::mem::take(&mut self.incoming_entries);
        let next_notes = std::mem::take(&mut self.incoming_notes);
        if self.entries != next_entries || self.notes != next_notes {
            let newly_in_progress = next_entries.iter().any(|q| {
                is_in_progress_quest(q)
                    && !self
                        .entries
                        .iter()
                        .any(|old| old.title == q.title && is_in_progress_quest(old))
            });
            if newly_in_progress && self.tracker_tab == TrackerTab::Available {
                self.tracker_tab = TrackerTab::Active;
                self.tracker_scroll_y = 0.0;
                self.tp_popup = None;
            }
            self.coord_cycle_idx.retain(|title, _| {
                let old_loc = self
                    .entries
                    .iter()
                    .find(|q| &q.title == title)
                    .map(|q| q.location.as_str());
                let new_loc = next_entries
                    .iter()
                    .find(|q| &q.title == title)
                    .map(|q| q.location.as_str());
                new_loc.is_some() && old_loc == new_loc
            });
            self.entries = next_entries;
            self.notes = next_notes;
            self.dirty = true;
            self.tracker_dirty = true;
            self.tracker_aux_dirty = true;
        }
    }
}

#[derive(Clone, Debug)]
struct BtnSpec {
    rect: Rect4,
    image: String,
    up: usize,
    down: usize,
    over: usize,
}

#[derive(Clone, Debug)]
struct QuestLayout {
    main: Rect4,
    main_img: String,
    close: BtnSpec,
    bulletin: BtnSpec,
    system: BtnSpec,
    personal: BtnSpec,
    page: Rect4,
    page_img: String,
    list: Rect4,
    delete: BtnSpec,
    save: BtnSpec,
}

fn read_btn(ini: &Ini, section: &str, fallback_rect: Rect4, fallback_img: &str, checkbox: bool) -> BtnSpec {
    let sec = ini.find(section);
    let rect = sec
        .map(|s| s.rect())
        .filter(|r| r.w > 0.0 && r.h > 0.0)
        .unwrap_or(fallback_rect);
    let image = sec
        .and_then(|s| s.str("Image"))
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_img)
        .to_string();
    let (def_up, def_down, def_over) = if checkbox { (1, 0, 0) } else { (0, 1, 2) };
    let up = sec.and_then(|s| s.num("Up")).map(|v| v as usize).unwrap_or(def_up);
    let down = sec.and_then(|s| s.num("Down")).map(|v| v as usize).unwrap_or(def_down);
    let over = sec.and_then(|s| s.num("Over")).map(|v| v as usize).unwrap_or(def_over);
    BtnSpec { rect, image, up, down, over }
}

fn rect4(x: f32, y: f32, w: f32, h: f32) -> Rect4 {
    Rect4 { x, y, w, h }
}

impl QuestLayout {
    fn load(files: &Files) -> Self {
        let main_ini = Ini::load(files, INI_MAIN);
        let sys_ini = Ini::load(files, INI_SYSTEM);
        let per_ini = Ini::load(files, INI_PERSONAL);

        let main = main_ini
            .find("Main")
            .map(|s| s.rect())
            .filter(|r| r.w > 0.0 && r.h > 0.0)
            .unwrap_or_else(|| rect4(182.0, 100.0, 433.0, 300.0));
        let main_img = main_ini
            .find("Main")
            .and_then(|s| s.str("Image"))
            .unwrap_or(r"\Spr\Ui3\任务记事\任务记事.spr")
            .to_string();

        let page = sys_ini
            .find("Main")
            .map(|s| s.rect())
            .filter(|r| r.w > 0.0 && r.h > 0.0)
            .unwrap_or_else(|| rect4(18.0, 42.0, 397.0, 255.0));
        let page_img = sys_ini
            .find("Main")
            .and_then(|s| s.str("Image"))
            .unwrap_or(r"\Spr\Ui3\任务记事\任务记事－分页.spr")
            .to_string();

        let list_outer = sys_ini.find("List").map(|s| s.rect()).unwrap_or_else(|| rect4(2.0, 2.0, 395.0, 233.0));
        let list_inner = sys_ini.find("List_List").map(|s| s.rect()).filter(|r| r.w > 0.0 && r.h > 0.0).unwrap_or_else(|| rect4(2.0, 0.0, 382.0, 233.0));
        let list = rect4(
            list_outer.x + list_inner.x,
            list_outer.y + list_inner.y,
            list_inner.w,
            list_inner.h,
        );

        Self {
            main,
            main_img,
            close: read_btn(&main_ini, "CloseBtn", rect4(209.0, 277.0, 205.0, 19.0), r"\spr\Ui3\任务记事\任务记事－关闭.spr", false),
            bulletin: read_btn(&main_ini, "BulletinBtn", rect4(19.0, 24.0, 133.0, 18.0), r"\spr\Ui3\任务记事\游戏更新历史.spr", true),
            system: read_btn(&main_ini, "SystemBtn", rect4(152.0, 24.0, 129.0, 18.0), r"\spr\Ui3\任务记事\游戏任务记录.spr", true),
            personal: read_btn(&main_ini, "PersonalBtn", rect4(281.0, 24.0, 129.0, 18.0), r"\spr\Ui3\任务记事\个人游戏记事.spr", true),
            page,
            page_img,
            list,
            delete: read_btn(&sys_ini, "DeleteBtn", rect4(1.0, 235.0, 191.0, 19.0), r"\spr\Ui3\任务记事\任务记事－删除.spr", false),
            save: read_btn(&per_ini, "SaveBtn", rect4(1.0, 235.0, 191.0, 19.0), r"\spr\Ui3\任务记事\任务记事－保存.spr", false),
        }
    }
}

pub const WINDOW_SIZE: Vec2 = Vec2::new(433.0, 300.0);

/// Returns true when `p` (local to the Quest panel) lies on a draggable bare frame area.
pub fn is_bare_at(p: Vec2) -> bool {
    let inside = |x: f32, y: f32, w: f32, h: f32| p.x >= x && p.x < x + w && p.y >= y && p.y < y + h;
    if p.x < 0.0 || p.y < 0.0 || p.x >= WINDOW_SIZE.x || p.y >= WINDOW_SIZE.y {
        return false;
    }
    let on_tabs = inside(19.0, 24.0, 391.0, 18.0);
    let on_page = inside(18.0, 42.0, 397.0, 233.0);
    let on_bottom_btns = inside(18.0, 275.0, 397.0, 22.0);
    !(on_tabs || on_page || on_bottom_btns)
}

#[derive(Component)]
pub struct QuestPanel;

#[derive(Component)]
pub struct QuestBodyViewport;

#[derive(Component)]
pub struct QuestBody;

#[derive(Clone, Copy, PartialEq, Eq)]
enum QuestBtnKind {
    Close,
    Tab(QuestTab),
    Delete,
    Save,
}

#[derive(Component)]
pub struct QuestBtn {
    kind: QuestBtnKind,
    frames: Vec<Handle<Image>>,
    up: usize,
    down: usize,
    over: usize,
    was_hot: bool,
}

fn abs_node(r: Rect4) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(r.x),
        top: Val::Px(r.y),
        width: Val::Px(r.w),
        height: Val::Px(r.h),
        ..default()
    }
}

fn spawn_spr_btn(
    parent: &mut ChildSpawnerCommands,
    files: &Files,
    images: &mut Assets<Image>,
    spec: &BtnSpec,
    kind: QuestBtnKind,
    initial_frame: usize,
) {
    let frames = load_spr_frames(files, images, &spec.image);
    let img_node = frames
        .get(initial_frame)
        .or_else(|| frames.first())
        .cloned()
        .map(ImageNode::new)
        .unwrap_or_else(|| ImageNode::solid_color(BG_CLOSE));
    parent.spawn((
        abs_node(spec.rect),
        img_node,
        QuestBtn {
            kind,
            frames,
            up: spec.up,
            down: spec.down,
            over: spec.over,
            was_hot: false,
        },
    ));
}

pub fn spawn_quest_panel(
    commands: &mut Commands,
    files: &Files,
    images: &mut Assets<Image>,
) {
    let layout = QuestLayout::load(files);
    let main_bg = load_spr_frame(files, images, &layout.main_img, 0);
    let page_bg = load_spr_frame(files, images, &layout.page_img, 0);

    let mut root = commands.spawn((
        Node {
            display: Display::None,
            ..abs_node(layout.main)
        },
        GlobalZIndex(UiLayer::DOCK_LEFT),
        UiBlocker,
        UiSurface::new(UiSurfaceKind::QuestPanel, UiLayer::DOCK_LEFT),
        QuestPanel,
    ));
    if let Some(bg) = main_bg {
        root.insert(ImageNode::new(bg));
    } else {
        root.insert((BackgroundColor(BG_PANEL), BorderColor::all(BORDER_GOLD)));
    }

    root.with_children(|w| {
        spawn_spr_btn(w, files, images, &layout.bulletin, QuestBtnKind::Tab(QuestTab::Bulletin), layout.bulletin.up);
        spawn_spr_btn(w, files, images, &layout.system, QuestBtnKind::Tab(QuestTab::System), layout.system.down);
        spawn_spr_btn(w, files, images, &layout.personal, QuestBtnKind::Tab(QuestTab::Personal), layout.personal.up);

        let mut page = w.spawn(abs_node(layout.page));
        if let Some(bg) = page_bg {
            page.insert(ImageNode::new(bg));
        }
        page.with_children(|p| {
            p.spawn((
                Node {
                    overflow: Overflow::clip(),
                    ..abs_node(layout.list)
                },
                QuestBodyViewport,
            ))
            .with_children(|vp| {
                vp.spawn((
                    Node {
                        width: Val::Px(layout.list.w),
                        padding: UiRect::all(Val::Px(6.0)),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(6.0),
                        ..default()
                    },
                    QuestBody,
                ));
            });

            spawn_spr_btn(p, files, images, &layout.delete, QuestBtnKind::Delete, layout.delete.up);
            spawn_spr_btn(p, files, images, &layout.save, QuestBtnKind::Save, layout.save.up);
        });

        // Spawn CloseBtn after the sub-page so it sits on top at (209, 277).
        spawn_spr_btn(w, files, images, &layout.close, QuestBtnKind::Close, layout.close.up);
    });
}

pub fn update_quest_input(
    hotkeys: crate::hotkeys::Hotkeys,
    mouse: Res<ButtonInput<MouseButton>>,
    mut wheel: MessageReader<MouseWheel>,
    f: Res<Form>,
    dialog: Res<DialogState>,
    minimap: Res<crate::minimap::MinimapState>,
    chat: Res<crate::chat_ui::ChatState>,
    mut actions: ResMut<HudActions>,
    mut state: ResMut<QuestJournalState>,
    mut ui_pointer: ResMut<UiPointerState>,
    audio: Res<Audio>,
    mut btn_q: Query<(&mut QuestBtn, &ComputedNode, &UiGlobalTransform, &mut ImageNode, &mut Node)>,
    vp_q: Query<(&ComputedNode, &UiGlobalTransform), With<QuestBodyViewport>>,
    body_q: Query<&ComputedNode, With<QuestBody>>,
) {
    if !f.in_game {
        return;
    }
    if dialog.open || dialog.dead {
        return;
    }

    let allow_keys = !chat.typing && !minimap.blocks_keyboard() && ui_pointer.active_modal.is_none();
    if (allow_keys && hotkeys.pressed(crate::hotkeys::HotkeyAction::ToggleQuests)) || std::mem::take(&mut actions.toggle_quests) {
        state.open = !state.open;
        if state.open {
            state.dirty = true;
        }
        audio.play_ui(UiSound::WndOpenClose);
    }

    if !state.open {
        return;
    }

    let phys_cursor = if ui_pointer.allows(UiSurfaceKind::QuestPanel) {
        ui_pointer.cursor_phys
    } else {
        None
    };

    // Scroll quest body with mouse wheel when hovering over the list viewport.
    if let Some(pt) = phys_cursor {
        let over_vp = vp_q
            .iter()
            .any(|(cn, tf)| cn.size.x > 0.0 && cn.contains_point(*tf, pt));
        if over_vp {
            let vp_h = vp_q.iter().next().map(|(cn, _)| cn.size.y).unwrap_or(233.0);
            let body_h = body_q.iter().next().map(|cn| cn.size.y).unwrap_or(0.0);
            let max_scroll = (body_h - vp_h).max(0.0);
            for ev in wheel.read() {
                let dy = match ev.unit {
                    MouseScrollUnit::Line => ev.y * 24.0,
                    MouseScrollUnit::Pixel => ev.y,
                };
                state.scroll_y = (state.scroll_y - dy).clamp(0.0, max_scroll);
            }
        }
    }

    let pressed = mouse.pressed(MouseButton::Left) && ui_pointer.allows_left(UiSurfaceKind::QuestPanel);
    let released = mouse.just_released(MouseButton::Left) && ui_pointer.allows_left(UiSurfaceKind::QuestPanel);

    for (mut btn, cn, tf, mut img, mut node) in &mut btn_q {
        let visible = match btn.kind {
            QuestBtnKind::Delete => state.tab == QuestTab::System,
            QuestBtnKind::Save => state.tab == QuestTab::Personal,
            _ => true,
        };
        let want_disp = if visible { Display::Flex } else { Display::None };
        if node.display != want_disp {
            node.display = want_disp;
        }
        if !visible {
            btn.was_hot = false;
            continue;
        }

        let hot = cn.size.x > 0.0 && phys_cursor.is_some_and(|pt| cn.contains_point(*tf, pt));
        if hot && !btn.was_hot {
            audio.play_ui(UiSound::OverOutgameBtn);
        }
        btn.was_hot = hot;

        let frame = match btn.kind {
            QuestBtnKind::Tab(tab) => {
                if state.tab == tab || (hot && pressed) {
                    btn.down
                } else {
                    btn.up
                }
            }
            _ => {
                if hot && pressed {
                    btn.down
                } else if hot {
                    btn.over
                } else {
                    btn.up
                }
            }
        };
        if let Some(h) = btn.frames.get(frame).or_else(|| btn.frames.first()) {
            if img.image != *h {
                img.image = h.clone();
            }
        }

        if hot && released {
            ui_pointer.consume_left();
            match btn.kind {
                QuestBtnKind::Close => {
                    state.open = false;
                    audio.play_ui(UiSound::WndOpenClose);
                }
                QuestBtnKind::Tab(tab) => {
                    if state.tab != tab {
                        state.tab = tab;
                        state.scroll_y = 0.0;
                        state.dirty = true;
                        audio.play_ui(UiSound::OverOutgameBtn);
                    }
                }
                QuestBtnKind::Delete | QuestBtnKind::Save => {
                    audio.play_ui(UiSound::OverOutgameBtn);
                }
            }
        }
    }
}

fn status_badge(status: &str) -> (&'static str, Color) {
    match status {
        "active" => ("[Đang làm]", TEXT_AMBER),
        "ready" => ("[Có thể nhận]", TEXT_JADE),
        "done" => ("[Hoàn thành]", TEXT_CYAN),
        _ => ("[Chưa đủ cấp]", TEXT_MUTED),
    }
}

pub fn sync_quest_ui(
    mut commands: Commands,
    f: Res<Form>,
    mut state: ResMut<QuestJournalState>,
    mut panel_q: Query<&mut Node, With<QuestPanel>>,
    mut body_q: Query<(Entity, Option<&Children>, &mut Node), (With<QuestBody>, Without<QuestPanel>)>,
) {
    if !f.in_game {
        return;
    }
    let want_disp = if state.open {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut panel_q {
        if node.display != want_disp {
            node.display = want_disp;
        }
    }
    if !state.open {
        return;
    }

    let Ok((body_entity, children, mut body_node)) = body_q.single_mut() else {
        return;
    };
    let want_top = Val::Px(-state.scroll_y);
    if body_node.top != want_top {
        body_node.top = want_top;
    }

    if !state.dirty {
        return;
    }
    state.dirty = false;

    if let Some(ch) = children {
        for child in ch.iter() {
            commands.entity(child).despawn();
        }
    }

    let wrap_w = 370.0;
    let list_green = Color::srgb_u8(218, 255, 165);
    commands.entity(body_entity).with_children(|body| match state.tab {
        QuestTab::System => {
            let active_entries: Vec<&ClientQuestEntry> = state
                .entries
                .iter()
                .filter(|q| q.status != "done" && !is_hidden_locked_sect_quest(q))
                .collect();

            if active_entries.is_empty() {
                body.spawn((
                    BitmapText::label("Hiện không có nhiệm vụ nào chưa hoàn thành.", 12.0, list_green)
                        .wrapped(wrap_w),
                ));
            } else {
                for q in active_entries {
                    let (badge, badge_color) = status_badge(&q.status);
                    body.spawn((
                        Node {
                            width: Val::Percent(100.0),
                            padding: UiRect::bottom(Val::Px(6.0)),
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(2.0),
                            ..default()
                        },
                    ))
                    .with_children(|card| {
                        card.spawn((
                            BitmapText::label(format!("{badge} {}", q.title), 12.0, badge_color)
                                .wrapped(wrap_w),
                        ));
                        let mut npc_names = extract_npc_highlights(&q.location);
                        if q.title.contains("Dã Tẩu")
                            && !npc_names.iter().any(|n| n.eq_ignore_ascii_case("Dã Tẩu"))
                        {
                            npc_names.push("Dã Tẩu".to_string());
                        }
                        if !q.location.is_empty() {
                            card.spawn(highlighted_bitmap_text(
                                &format!("Vị trí: {}", q.location),
                                11.5,
                                wrap_w,
                                TEXT_GOLD,
                                &npc_names,
                            ));
                        }
                        if !q.desc.is_empty() {
                            card.spawn(highlighted_bitmap_text(
                                &q.desc,
                                11.5,
                                wrap_w,
                                list_green,
                                &npc_names,
                            ));
                        }
                    });
                }
            }
        }
        QuestTab::Personal => {
            if state.notes.is_empty() {
                body.spawn((
                    BitmapText::label("Chưa có ghi chú cá nhân nào.", 12.0, list_green)
                        .wrapped(wrap_w),
                ));
            } else {
                for note in &state.notes {
                    body.spawn((
                        BitmapText::label(note.clone(), 12.0, list_green)
                            .wrapped(wrap_w),
                    ));
                }
            }
        }
        QuestTab::Bulletin => {
            let done_entries: Vec<&ClientQuestEntry> = state
                .entries
                .iter()
                .filter(|q| q.status == "done")
                .collect();
            if done_entries.is_empty() {
                body.spawn((
                    BitmapText::label("Chưa có nhiệm vụ nào hoàn thành.", 12.0, list_green)
                        .wrapped(wrap_w),
                ));
            } else {
                for q in done_entries {
                    body.spawn((
                        BitmapText::label(format!("[Hoàn thành] {}", q.title), 12.0, TEXT_CYAN)
                            .wrapped(wrap_w),
                    ));
                }
            }
        }
    });
}

#[derive(Component)]
pub struct QuestTrackerPanel;

#[derive(Component)]
pub struct QuestTrackerPill;

#[derive(Component)]
pub struct QuestTrackerTitleText;

#[derive(Component)]
pub struct QuestTrackerModeText;

#[derive(Component)]
pub struct QuestTrackerViewport;

#[derive(Component)]
pub struct QuestTrackerBody;

#[derive(Component)]
pub struct QuestTrackerScrollbar;

#[derive(Component)]
pub struct QuestTrackerTabBar;

#[derive(Component)]
pub struct QuestTpPopup;

#[derive(Component)]
pub struct QuestTrackerThumb;

#[derive(Clone, Debug, PartialEq, Eq)]
enum TrackerBtnKind {
    Expand,
    Collapse,
    ToggleMode,
    SelectTab(TrackerTab),
    ScrollUp,
    ScrollDown,
    ToggleCard(String),
    Navigate {
        title: String,
        coords: Vec<(i32, i32)>,
    },
    Teleport(String),
    OpenChoicePopup {
        title: String,
        location: String,
        use_teleport: bool,
    },
    ConfirmTpChoice {
        title: String,
        choice_idx: usize,
        use_teleport: bool,
        local_coord: Option<(i32, i32)>,
    },
    CloseTpPopup,
}

#[derive(Component)]
pub struct QuestTrackerBtn {
    kind: TrackerBtnKind,
    hover_style: bool,
    was_hot: bool,
}

fn spawn_trk_action_btn(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    kind: TrackerBtnKind,
    height: f32,
    pad_x: f32,
) {
    parent
        .spawn((
            Node {
                height: Val::Px(height),
                padding: UiRect::axes(Val::Px(pad_x), Val::Px(0.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect::all(Val::Px(1.0)),
                flex_shrink: 0.0,
                ..default()
            },
            BackgroundColor(TRK_BTN_BG),
            BorderColor::all(TRK_BTN_BORDER),
            QuestTrackerBtn {
                kind,
                hover_style: true,
                was_hot: false,
            },
        ))
        .with_children(|b| {
            b.spawn(BitmapText::label(label, 11.0, TRK_TEXT_CREAM));
        });
}

pub fn spawn_quest_tracker(commands: &mut Commands) {
    // Collapsed pill ("< NV", 46x26px) anchored below minimap.
    commands
        .spawn((
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                right: Val::Px(4.0),
                top: Val::Px(TRK_DEFAULT_TOP),
                width: Val::Px(TRK_PILL_W),
                height: Val::Px(TRK_PILL_H),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(TRK_BTN_BG),
            BorderColor::all(TRK_BTN_BORDER),
            GlobalZIndex(UiLayer::HUD_MINIMAP),
            UiBlocker,
            UiSurface::new(UiSurfaceKind::QuestTracker, UiLayer::HUD_MINIMAP),
            QuestTrackerPill,
            QuestTrackerBtn {
                kind: TrackerBtnKind::Expand,
                hover_style: true,
                was_hot: false,
            },
        ))
        .with_children(|p| {
            p.spawn(BitmapText::label("< NV", 11.5, TRK_TEXT_CREAM));
        });

    // Expanded panel anchored below minimap.
    commands
        .spawn((
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                right: Val::Px(4.0),
                top: Val::Px(TRK_DEFAULT_TOP),
                width: Val::Px(259.0),
                flex_direction: FlexDirection::Column,
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(TRK_BODY_BG),
            GlobalZIndex(UiLayer::HUD_MINIMAP),
            UiBlocker,
            UiSurface::new(UiSurfaceKind::QuestTracker, UiLayer::HUD_MINIMAP),
            QuestTrackerPanel,
        ))
        .with_children(|panel| {
            // Header bar (26px) with bottom gold divider (1px).
            panel
                .spawn((
                    Node {
                        width: Val::Percent(100.0),
                        height: Val::Px(TRK_HEADER_H),
                        padding: UiRect::new(Val::Px(9.0), Val::Px(2.0), Val::Px(0.0), Val::Px(0.0)),
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::SpaceBetween,
                        border: UiRect::bottom(Val::Px(1.0)),
                        flex_shrink: 0.0,
                        ..default()
                    },
                    BackgroundColor(TRK_HEADER_BG),
                    BorderColor::all(TRK_DIVIDER),
                ))
                .with_children(|hdr| {
                    hdr.spawn((
                        BitmapText::label("Theo dõi nhiệm vụ", TRK_FONT_TITLE, TRK_TEXT_CREAM),
                        QuestTrackerTitleText,
                    ));
                    hdr.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(6.0),
                        ..default()
                    })
                    .with_children(|right| {
                        right
                            .spawn((
                                Node {
                                    height: Val::Px(22.0),
                                    padding: UiRect::axes(Val::Px(4.0), Val::Px(0.0)),
                                    justify_content: JustifyContent::Center,
                                    align_items: AlignItems::Center,
                                    ..default()
                                },
                                QuestTrackerBtn {
                                    kind: TrackerBtnKind::ToggleMode,
                                    hover_style: false,
                                    was_hot: false,
                                },
                            ))
                            .with_children(|m| {
                                m.spawn((
                                    BitmapText::label("Nhật ký", 11.0, TRK_TEXT_JADE),
                                    QuestTrackerModeText,
                                ));
                            });
                        spawn_trk_action_btn(right, ">", TrackerBtnKind::Collapse, 22.0, 7.0);
                    });
                });

            // Pinned 2-tab bar ("Đang làm" / "Chưa nhận") shown in Track mode.
            panel.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Px(24.0),
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Stretch,
                    border: UiRect::bottom(Val::Px(1.0)),
                    flex_shrink: 0.0,
                    ..default()
                },
                BackgroundColor(TRK_HEADER_BG),
                BorderColor::all(TRK_DIVIDER),
                QuestTrackerTabBar,
            ));

            // Body area: clipped quest list + optional slim right scrollbar.
            panel
                .spawn(Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Stretch,
                    ..default()
                })
                .with_children(|row| {
                    row.spawn((
                        Node {
                            flex_grow: 1.0,
                            min_width: Val::Px(0.0),
                            max_height: Val::Px(240.0),
                            overflow: Overflow::clip(),
                            ..default()
                        },
                        QuestTrackerViewport,
                    ))
                    .with_children(|vp| {
                        vp.spawn((
                            Node {
                                width: Val::Percent(100.0),
                                padding: UiRect::all(Val::Px(4.0)),
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(4.0),
                                ..default()
                            },
                            QuestTrackerBody,
                        ));
                    });

                    // Slim scrollbar (`^`, track/thumb, `v`) shown only when list overflows.
                    row.spawn((
                        Node {
                            display: Display::None,
                            width: Val::Px(TRK_SCROLL_W),
                            flex_direction: FlexDirection::Column,
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::SpaceBetween,
                            padding: UiRect::axes(Val::Px(0.0), Val::Px(2.0)),
                            flex_shrink: 0.0,
                            ..default()
                        },
                        QuestTrackerScrollbar,
                    ))
                    .with_children(|sb| {
                        spawn_trk_action_btn(sb, "^", TrackerBtnKind::ScrollUp, 18.0, 4.0);
                        sb.spawn((
                            Node {
                                width: Val::Px(3.0),
                                flex_grow: 1.0,
                                margin: UiRect::axes(Val::Px(0.0), Val::Px(2.0)),
                                ..default()
                            },
                            BackgroundColor(TRK_SCROLL_TRACK),
                        ))
                        .with_children(|track| {
                            track.spawn((
                                Node {
                                    position_type: PositionType::Absolute,
                                    left: Val::Px(-1.0),
                                    top: Val::Px(0.0),
                                    width: Val::Px(5.0),
                                    height: Val::Px(16.0),
                                    ..default()
                                },
                                BackgroundColor(TRK_SCROLL_THUMB),
                                QuestTrackerThumb,
                            ));
                        });
                        spawn_trk_action_btn(sb, "v", TrackerBtnKind::ScrollDown, 18.0, 4.0);
                    });
                });
        });

    // Floating choice popup for multi-destination quests (e.g. join sect choices).
    commands.spawn((
        Node {
            display: Display::None,
            position_type: PositionType::Absolute,
            right: Val::Px(268.0),
            top: Val::Px(TRK_DEFAULT_TOP),
            width: Val::Px(210.0),
            padding: UiRect::all(Val::Px(6.0)),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(4.0),
            border: UiRect::all(Val::Px(1.0)),
            ..default()
        },
        BackgroundColor(TRK_HEADER_BG),
        BorderColor::all(TRK_DIVIDER),
        GlobalZIndex(UiLayer::HUD_MINIMAP),
        UiBlocker,
        UiSurface::new(UiSurfaceKind::QuestTracker, UiLayer::HUD_MINIMAP),
        QuestTpPopup,
    ));
}

#[allow(clippy::too_many_arguments)]
pub fn update_quest_tracker_input(
    mouse: Res<ButtonInput<MouseButton>>,
    mut wheel: MessageReader<MouseWheel>,
    f: Res<Form>,
    dialog: Res<DialogState>,
    net: Res<crate::Net>,
    mut minimap: ResMut<crate::minimap::MinimapState>,
    mut state: ResMut<QuestJournalState>,
    mut ui_pointer: ResMut<UiPointerState>,
    audio: Res<Audio>,
    mut btn_q: Query<(&mut QuestTrackerBtn, &ComputedNode, &UiGlobalTransform, Option<&mut BackgroundColor>, Option<&mut BorderColor>, Option<&Children>)>,
    mut text_q: Query<&mut BitmapText>,
    panel_q: Query<(&ComputedNode, &UiGlobalTransform), With<QuestTrackerPanel>>,
    vp_q: Query<&ComputedNode, With<QuestTrackerViewport>>,
    body_q: Query<&ComputedNode, With<QuestTrackerBody>>,
) {
    if !f.in_game || minimap.expanded {
        if state.tp_popup.take().is_some() {
            state.tracker_aux_dirty = true;
        }
        return;
    }

    let phys_cursor = if ui_pointer.allows(UiSurfaceKind::QuestTracker) {
        ui_pointer.cursor_phys
    } else {
        None
    };

    let vp_h = vp_q.iter().next().map(|cn| cn.size.y).unwrap_or(0.0);
    let body_h = body_q.iter().next().map(|cn| cn.size.y).unwrap_or(0.0);
    let max_scroll = (body_h - vp_h).max(0.0);

    // Mouse wheel scroll over expanded tracker panel (±3 lines ≈ 60px per tick).
    if !state.tracker_collapsed && max_scroll > 0.0 {
        if let Some(pt) = phys_cursor {
            let over_panel = panel_q
                .iter()
                .any(|(cn, tf)| cn.size.x > 0.0 && cn.contains_point(*tf, pt));
            if over_panel {
                for ev in wheel.read() {
                    let dy = match ev.unit {
                        MouseScrollUnit::Line => ev.y * TRK_SCROLL_STEP * 3.0,
                        MouseScrollUnit::Pixel => ev.y,
                    };
                    state.tracker_scroll_y = (state.tracker_scroll_y - dy).clamp(0.0, max_scroll);
                }
            }
        }
    }

    let allow_click = !dialog.open && !dialog.dead;
    if !allow_click && state.tp_popup.take().is_some() {
        state.tracker_aux_dirty = true;
    }
    let released = allow_click
        && mouse.just_released(MouseButton::Left)
        && ui_pointer.allows_left(UiSurfaceKind::QuestTracker);

    for (mut btn, cn, tf, bg_opt, border_opt, children_opt) in &mut btn_q {
        let hot = allow_click
            && cn.size.x > 0.0
            && phys_cursor.is_some_and(|pt| cn.contains_point(*tf, pt));
        if hot && !btn.was_hot {
            audio.play_ui(UiSound::OverOutgameBtn);
        }
        btn.was_hot = hot;

        if btn.hover_style {
            if let Some(mut bg) = bg_opt {
                bg.0 = if hot { TRK_BTN_BG_HOVER } else { TRK_BTN_BG };
            }
            if let Some(mut border) = border_opt {
                *border = BorderColor::all(if hot {
                    TRK_BTN_BORDER_HOVER
                } else {
                    TRK_BTN_BORDER
                });
            }
        }
        if matches!(btn.kind, TrackerBtnKind::ToggleMode) {
            if let Some(children) = children_opt {
                for child in children.iter() {
                    if let Ok(mut bt) = text_q.get_mut(child) {
                        bt.color = if hot { TRK_TEXT_GOLD } else { TRK_TEXT_JADE };
                    }
                }
            }
        }

        if hot && released {
            ui_pointer.consume_left();
            match &btn.kind {
                TrackerBtnKind::Expand => {
                    state.tracker_collapsed = false;
                    state.tracker_dirty = true;
                    audio.play_ui(UiSound::WndOpenClose);
                }
                TrackerBtnKind::Collapse => {
                    state.tracker_collapsed = true;
                    state.tp_popup = None;
                    state.tracker_aux_dirty = true;
                    audio.play_ui(UiSound::WndOpenClose);
                }
                TrackerBtnKind::ToggleMode => {
                    state.tracker_mode = match state.tracker_mode {
                        TrackerMode::Track => TrackerMode::Journal,
                        TrackerMode::Journal => TrackerMode::Track,
                    };
                    state.tracker_scroll_y = 0.0;
                    state.tp_popup = None;
                    state.tracker_dirty = true;
                    state.tracker_aux_dirty = true;
                    audio.play_ui(UiSound::OverOutgameBtn);
                }
                TrackerBtnKind::SelectTab(tab) => {
                    if state.tracker_tab != *tab {
                        state.tracker_tab = *tab;
                        state.tracker_scroll_y = 0.0;
                        state.tp_popup = None;
                        state.tracker_dirty = true;
                        state.tracker_aux_dirty = true;
                        audio.play_ui(UiSound::OverOutgameBtn);
                    }
                }
                TrackerBtnKind::ScrollUp => {
                    state.tracker_scroll_y = (state.tracker_scroll_y - TRK_SCROLL_STEP).clamp(0.0, max_scroll);
                }
                TrackerBtnKind::ScrollDown => {
                    state.tracker_scroll_y = (state.tracker_scroll_y + TRK_SCROLL_STEP).clamp(0.0, max_scroll);
                }
                TrackerBtnKind::ToggleCard(title) => {
                    let t = title.clone();
                    toggle_card_collapse(&mut state, &t);
                    audio.play_ui(UiSound::OverOutgameBtn);
                }
                TrackerBtnKind::Navigate { title, coords } => {
                    if !coords.is_empty() {
                        let idx = *state.coord_cycle_idx.get(title).unwrap_or(&0);
                        let coord = coords[idx % coords.len()];
                        minimap.pending_move_coord = Some(coord);
                        if coords.len() >= 2 {
                            state
                                .coord_cycle_idx
                                .insert(title.clone(), (idx + 1) % coords.len());
                        }
                        audio.play_ui(UiSound::OverOutgameBtn);
                    }
                }
                TrackerBtnKind::Teleport(title) => {
                    let now = std::time::Instant::now();
                    let ready = state
                        .last_tp_at
                        .is_none_or(|prev| now.duration_since(prev).as_millis() as u64 >= TP_COOLDOWN_MS);
                    if ready {
                        state.last_tp_at = Some(now);
                        let idx = *state.coord_cycle_idx.get(title).unwrap_or(&0);
                        let clean_title = title.replace(['\r', '\n'], " ");
                        let _ = net.tx.send(format!("quest_tp {clean_title}|{idx}"));
                        state
                            .coord_cycle_idx
                            .insert(title.clone(), idx.wrapping_add(1));
                        audio.play_ui(UiSound::OverOutgameBtn);
                    }
                }
                TrackerBtnKind::OpenChoicePopup {
                    title,
                    location,
                    use_teleport,
                } => {
                    let choices = extract_teleport_choices(location, &state.tracker_last_map);
                    if choices.len() >= 2 {
                        state.tp_popup = Some(TeleportChoicePopup {
                            quest_title: title.clone(),
                            use_teleport: *use_teleport,
                            choices,
                        });
                        state.tracker_aux_dirty = true;
                        audio.play_ui(UiSound::WndOpenClose);
                    } else if *use_teleport {
                        let now = std::time::Instant::now();
                        let ready = state
                            .last_tp_at
                            .is_none_or(|prev| now.duration_since(prev).as_millis() as u64 >= TP_COOLDOWN_MS);
                        if ready {
                            state.last_tp_at = Some(now);
                            let clean_title = title.replace(['\r', '\n'], " ");
                            let _ = net.tx.send(format!("quest_tp {clean_title}"));
                            audio.play_ui(UiSound::OverOutgameBtn);
                        }
                    } else if let Some(first) = choices.first().and_then(|c| c.local_coord) {
                        minimap.pending_move_coord = Some(first);
                        audio.play_ui(UiSound::OverOutgameBtn);
                    }
                }
                TrackerBtnKind::ConfirmTpChoice {
                    title,
                    choice_idx,
                    use_teleport,
                    local_coord,
                } => {
                    let title = title.clone();
                    let choice_idx = *choice_idx;
                    let use_teleport = *use_teleport;
                    let local_coord = *local_coord;
                    state.tp_popup = None;
                    state.tracker_aux_dirty = true;
                    if use_teleport {
                        let now = std::time::Instant::now();
                        let ready = state
                            .last_tp_at
                            .is_none_or(|prev| now.duration_since(prev).as_millis() as u64 >= TP_COOLDOWN_MS);
                        if ready {
                            state.last_tp_at = Some(now);
                            let clean_title = title.replace(['\r', '\n'], " ");
                            let _ = net.tx.send(format!("quest_tp {clean_title}|{choice_idx}"));
                            audio.play_ui(UiSound::OverOutgameBtn);
                        }
                    } else if let Some((x, y)) = local_coord {
                        minimap.pending_move_coord = Some((x, y));
                        audio.play_ui(UiSound::OverOutgameBtn);
                    }
                }
                TrackerBtnKind::CloseTpPopup => {
                    state.tp_popup = None;
                    state.tracker_aux_dirty = true;
                    audio.play_ui(UiSound::WndOpenClose);
                }
            }
            break;
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn sync_quest_tracker_ui(
    mut commands: Commands,
    f: Res<Form>,
    inv: Res<crate::inv_ui::InventoryState>,
    minimap: Res<crate::minimap::MinimapState>,
    window_q: Query<&Window>,
    minimap_q: Query<(&ComputedNode, &UiGlobalTransform), With<crate::minimap::MinimapRoot>>,
    mut state: ResMut<QuestJournalState>,
    mut pill_q: Query<&mut Node, (With<QuestTrackerPill>, Without<QuestTrackerPanel>, Without<QuestTrackerViewport>, Without<QuestTrackerBody>, Without<QuestTrackerScrollbar>, Without<QuestTrackerThumb>)>,
    mut panel_q: Query<&mut Node, (With<QuestTrackerPanel>, Without<QuestTrackerPill>, Without<QuestTrackerViewport>, Without<QuestTrackerBody>, Without<QuestTrackerScrollbar>, Without<QuestTrackerThumb>)>,
    mut vp_q: Query<(&mut Node, &ComputedNode), (With<QuestTrackerViewport>, Without<QuestTrackerPill>, Without<QuestTrackerPanel>, Without<QuestTrackerBody>, Without<QuestTrackerScrollbar>, Without<QuestTrackerThumb>)>,
    mut body_q: Query<(Entity, Option<&Children>, &mut Node, &ComputedNode), (With<QuestTrackerBody>, Without<QuestTrackerPill>, Without<QuestTrackerPanel>, Without<QuestTrackerViewport>, Without<QuestTrackerScrollbar>, Without<QuestTrackerThumb>)>,
    mut sb_q: Query<&mut Node, (With<QuestTrackerScrollbar>, Without<QuestTrackerPill>, Without<QuestTrackerPanel>, Without<QuestTrackerViewport>, Without<QuestTrackerBody>, Without<QuestTrackerThumb>)>,
    mut thumb_q: Query<&mut Node, (With<QuestTrackerThumb>, Without<QuestTrackerPill>, Without<QuestTrackerPanel>, Without<QuestTrackerViewport>, Without<QuestTrackerBody>, Without<QuestTrackerScrollbar>)>,
    mut title_q: Query<&mut BitmapText, (With<QuestTrackerTitleText>, Without<QuestTrackerModeText>)>,
    mut mode_q: Query<&mut BitmapText, (With<QuestTrackerModeText>, Without<QuestTrackerTitleText>)>,
) {
    let show = f.in_game && !minimap.expanded;
    let (win_w, win_h, scale_f) = window_q
        .iter()
        .next()
        .map(|w| (w.width(), w.height(), w.scale_factor().max(0.5)))
        .unwrap_or((1024.0, 768.0, 1.0));

    // Anchor immediately below the minimap's rendered bottom edge.
    let tracker_top = minimap_q
        .iter()
        .next()
        .filter(|(cn, _)| cn.size.y > 0.0)
        .map(|(cn, tf)| (tf.translation.y + cn.size.y * 0.5) / scale_f + 6.0)
        .unwrap_or(TRK_DEFAULT_TOP);

    if let Ok(mut pill_node) = pill_q.single_mut() {
        pill_node.display = if show && state.tracker_collapsed {
            Display::Flex
        } else {
            Display::None
        };
        pill_node.top = Val::Px(tracker_top);
    }

    let panel_w = tracker_width(win_w);
    let max_body_h = tracker_max_body_h(win_h);
    if let Ok(mut panel_node) = panel_q.single_mut() {
        panel_node.display = if show && !state.tracker_collapsed {
            Display::Flex
        } else {
            Display::None
        };
        panel_node.top = Val::Px(tracker_top);
        panel_node.width = Val::Px(panel_w);
    }

    if !show || state.tracker_collapsed {
        return;
    }

    if let Ok(mut bt) = title_q.single_mut() {
        let want = match state.tracker_mode {
            TrackerMode::Track => "Theo dõi nhiệm vụ",
            TrackerMode::Journal => "Nhật ký",
        };
        if bt.text != want {
            bt.text = want.to_string();
        }
    }
    if let Ok(mut bt) = mode_q.single_mut() {
        let want = match state.tracker_mode {
            TrackerMode::Track => "Nhật ký",
            TrackerMode::Journal => "Theo dõi",
        };
        if bt.text != want {
            bt.text = want.to_string();
        }
    }

    let Ok((mut vp_node, vp_cn)) = vp_q.single_mut() else {
        return;
    };
    vp_node.max_height = Val::Px(max_body_h);

    let Ok((body_entity, children, mut body_node, body_cn)) = body_q.single_mut() else {
        return;
    };

    let current_map = crate::minimap::display_map_name(minimap.loaded_dir.as_deref());
    if state.tracker_last_map != current_map {
        state.tracker_last_map = current_map.clone();
        state.tracker_dirty = true;
        state.tracker_aux_dirty = true;
    }
    let has_shf = has_shenxingfu(&inv);
    if state.tracker_has_shf != has_shf {
        state.tracker_has_shf = has_shf;
        state.tracker_dirty = true;
        state.tracker_aux_dirty = true;
    }

    let body_h = body_cn.size.y;
    let vp_h = vp_cn.size.y.min(max_body_h);
    let overflows = vp_h > 0.0 && body_h > vp_h + 1.0;
    let max_scroll = if overflows { (body_h - vp_h).max(0.0) } else { 0.0 };
    if state.tracker_scroll_y > max_scroll {
        state.tracker_scroll_y = max_scroll;
    }
    let want_top = Val::Px(-state.tracker_scroll_y);
    if body_node.top != want_top {
        body_node.top = want_top;
    }

    if let Ok(mut sb_node) = sb_q.single_mut() {
        sb_node.display = if overflows { Display::Flex } else { Display::None };
    }
    if overflows {
        if let Ok(mut thumb_node) = thumb_q.single_mut() {
            let track_h = (vp_h - 44.0).max(16.0);
            let thumb_h = (track_h * (vp_h / body_h)).clamp(8.0, track_h);
            let thumb_y = if max_scroll > 0.0 {
                (track_h - thumb_h) * (state.tracker_scroll_y / max_scroll)
            } else {
                0.0
            };
            thumb_node.height = Val::Px(thumb_h);
            thumb_node.top = Val::Px(thumb_y);
        }
    }

    if !state.tracker_dirty {
        return;
    }
    state.tracker_dirty = false;

    if let Some(ch) = children {
        for child in ch.iter() {
            commands.entity(child).despawn();
        }
    }

    let visible =
        visible_tracker_entries_for_tab(&state.entries, state.tracker_mode, state.tracker_tab);
    let text_wrap_w = (panel_w - if overflows { 32.0 } else { 18.0 }).max(120.0);
    let header_wrap_w = (text_wrap_w - 76.0).max(80.0);

    commands.entity(body_entity).with_children(|body| {
        if visible.is_empty() && !(state.tracker_mode == TrackerMode::Journal && !state.notes.is_empty()) {
            let empty_msg = match (state.tracker_mode, state.tracker_tab) {
                (TrackerMode::Track, TrackerTab::Active) => "Chưa có nhiệm vụ đang làm.",
                (TrackerMode::Track, TrackerTab::Available) => "Không còn nhiệm vụ chưa nhận.",
                (TrackerMode::Journal, _) => "Nhật ký trống.",
            };
            body.spawn(BitmapText::label(empty_msg, TRK_FONT_BODY, TRK_TEXT_MUTED).wrapped(text_wrap_w));
            return;
        }

        for q in visible {
            let collapsed = state.collapsed_quests.contains(&q.title);
            let marker = if collapsed { "+" } else { "-" };
            let title_color = tracker_category_color(&q.status);
            let choices = extract_teleport_choices(&q.location, &current_map);
            let has_multi_choices = choices.len() >= 2;
            let mut nav_coords = extract_all_coords_for_map(&q.location, &current_map);
            if nav_coords.is_empty() {
                nav_coords = extract_all_coords_for_map(&q.desc, &current_map);
            }
            let has_nav = !nav_coords.is_empty();
            let can_tp = has_shf
                && q.status != "done"
                && (extract_any_coord(&q.location).is_some()
                    || extract_any_coord(&q.desc).is_some());
            let has_header_btn = has_nav || can_tp;
            let title_wrap = if has_header_btn { header_wrap_w } else { (text_wrap_w - 10.0).max(90.0) };

            body.spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(2.0),
                ..default()
            })
            .with_children(|card| {
                // Header row: clickable title bar (toggles this card only) + optional inline action button.
                card.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        padding: UiRect::axes(Val::Px(4.0), Val::Px(2.0)),
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::SpaceBetween,
                        column_gap: Val::Px(4.0),
                        ..default()
                    },
                    BackgroundColor(TRK_ROW_SECTION_BG),
                ))
                .with_children(|hdr| {
                    hdr.spawn((
                        Node {
                            flex_grow: 1.0,
                            min_width: Val::Px(0.0),
                            padding: UiRect::axes(Val::Px(1.0), Val::Px(1.0)),
                            ..default()
                        },
                        QuestTrackerBtn {
                            kind: TrackerBtnKind::ToggleCard(q.title.clone()),
                            hover_style: false,
                            was_hot: false,
                        },
                    ))
                    .with_children(|t| {
                        t.spawn(
                            BitmapText::label(format!("{marker} {}", q.title), TRK_FONT_BODY, title_color)
                                .wrapped(title_wrap),
                        );
                    });

                    if can_tp {
                        let tp_kind = if has_multi_choices {
                            TrackerBtnKind::OpenChoicePopup {
                                title: q.title.clone(),
                                location: q.location.clone(),
                                use_teleport: true,
                            }
                        } else {
                            TrackerBtnKind::Teleport(q.title.clone())
                        };
                        spawn_trk_action_btn(hdr, "Đến ngay", tp_kind, 18.0, 5.0);
                    } else if has_nav {
                        let nav_kind = if has_multi_choices {
                            TrackerBtnKind::OpenChoicePopup {
                                title: q.title.clone(),
                                location: q.location.clone(),
                                use_teleport: false,
                            }
                        } else {
                            TrackerBtnKind::Navigate {
                                title: q.title.clone(),
                                coords: nav_coords.clone(),
                            }
                        };
                        spawn_trk_action_btn(hdr, "Đến", nav_kind, 18.0, 5.0);
                    }
                });

                if !collapsed {
                    let mut npc_names = extract_npc_highlights(&q.location);
                    if q.title.contains("Dã Tẩu")
                        && !npc_names.iter().any(|n| n.eq_ignore_ascii_case("Dã Tẩu"))
                    {
                        npc_names.push("Dã Tẩu".to_string());
                    }
                    let detail_wrap = (text_wrap_w - 14.0).max(90.0);
                    card.spawn(Node {
                        width: Val::Percent(100.0),
                        padding: UiRect::new(Val::Px(12.0), Val::Px(4.0), Val::Px(0.0), Val::Px(3.0)),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(2.0),
                        ..default()
                    })
                    .with_children(|detail| {
                        if !q.location.is_empty() {
                            detail.spawn(highlighted_bitmap_text(
                                &q.location,
                                11.0,
                                detail_wrap,
                                TRK_TEXT_MUTED,
                                &npc_names,
                            ));
                        }
                        if !q.desc.is_empty() {
                            let desc_color = if q.status == "done" {
                                TRK_TEXT_JADE
                            } else {
                                TRK_TEXT_CREAM
                            };
                            detail.spawn(highlighted_bitmap_text(
                                &q.desc,
                                11.0,
                                detail_wrap,
                                desc_color,
                                &npc_names,
                            ));
                        }
                        if can_tp && has_nav {
                            detail.spawn(Node {
                                margin: UiRect::top(Val::Px(2.0)),
                                flex_direction: FlexDirection::Row,
                                ..default()
                            }).with_children(|row| {
                                let nav_kind = if has_multi_choices {
                                    TrackerBtnKind::OpenChoicePopup {
                                        title: q.title.clone(),
                                        location: q.location.clone(),
                                        use_teleport: false,
                                    }
                                } else {
                                    TrackerBtnKind::Navigate {
                                        title: q.title.clone(),
                                        coords: nav_coords.clone(),
                                    }
                                };
                                spawn_trk_action_btn(row, "Đến", nav_kind, 18.0, 5.0);
                            });
                        }
                    });
                }
            });
        }

        if state.tracker_mode == TrackerMode::Journal && !state.notes.is_empty() {
            const NOTES_KEY: &str = "__personal_notes__";
            let collapsed = state.collapsed_quests.contains(NOTES_KEY);
            let marker = if collapsed { "+" } else { "-" };
            body.spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(2.0),
                ..default()
            })
            .with_children(|card| {
                card.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        padding: UiRect::axes(Val::Px(4.0), Val::Px(2.0)),
                        ..default()
                    },
                    BackgroundColor(TRK_ROW_SECTION_BG),
                    QuestTrackerBtn {
                        kind: TrackerBtnKind::ToggleCard(NOTES_KEY.to_string()),
                        hover_style: false,
                        was_hot: false,
                    },
                ))
                .with_children(|hdr| {
                    hdr.spawn(BitmapText::label(
                        format!("{marker} Ghi chú ({})", state.notes.len()),
                        TRK_FONT_BODY,
                        TRK_TEXT_GOLD,
                    ));
                });
                if !collapsed {
                    card.spawn(Node {
                        width: Val::Percent(100.0),
                        padding: UiRect::new(Val::Px(12.0), Val::Px(4.0), Val::Px(0.0), Val::Px(2.0)),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(2.0),
                        ..default()
                    })
                    .with_children(|list| {
                        for note in &state.notes {
                            list.spawn(
                                BitmapText::label(note.clone(), 11.0, TRK_TEXT_CREAM)
                                    .wrapped((text_wrap_w - 14.0).max(90.0)),
                            );
                        }
                    });
                }
            });
        }
    });
}

#[allow(clippy::too_many_arguments)]
pub fn sync_quest_tracker_aux(
    mut commands: Commands,
    f: Res<Form>,
    minimap: Res<crate::minimap::MinimapState>,
    window_q: Query<&Window>,
    minimap_q: Query<(&ComputedNode, &UiGlobalTransform), With<crate::minimap::MinimapRoot>>,
    mut state: ResMut<QuestJournalState>,
    mut tab_bar_q: Query<(Entity, Option<&Children>, &mut Node), (With<QuestTrackerTabBar>, Without<QuestTpPopup>)>,
    mut popup_q: Query<(Entity, Option<&Children>, &mut Node), (With<QuestTpPopup>, Without<QuestTrackerTabBar>)>,
) {
    let show = f.in_game && !minimap.expanded && !state.tracker_collapsed;
    let (win_w, scale_f) = window_q
        .iter()
        .next()
        .map(|w| (w.width(), w.scale_factor().max(0.5)))
        .unwrap_or((1024.0, 1.0));
    let tracker_top = minimap_q
        .iter()
        .next()
        .filter(|(cn, _)| cn.size.y > 0.0)
        .map(|(cn, tf)| (tf.translation.y + cn.size.y * 0.5) / scale_f + 6.0)
        .unwrap_or(TRK_DEFAULT_TOP);
    let panel_w = tracker_width(win_w);

    if let Ok((_, _, mut node)) = tab_bar_q.single_mut() {
        node.display = if show && state.tracker_mode == TrackerMode::Track {
            Display::Flex
        } else {
            Display::None
        };
    }
    if let Ok((_, _, mut node)) = popup_q.single_mut() {
        node.display = if show && state.tp_popup.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        node.right = Val::Px(panel_w + 10.0);
        node.top = Val::Px(tracker_top);
    }

    if !state.tracker_aux_dirty {
        return;
    }
    state.tracker_aux_dirty = false;

    if let Ok((tab_ent, children, _)) = tab_bar_q.single_mut() {
        if let Some(ch) = children {
            for c in ch.iter() {
                commands.entity(c).despawn();
            }
        }
        let n_active =
            visible_tracker_entries_for_tab(&state.entries, TrackerMode::Track, TrackerTab::Active)
                .len();
        let n_avail = visible_tracker_entries_for_tab(
            &state.entries,
            TrackerMode::Track,
            TrackerTab::Available,
        )
        .len();
        let active_tab = state.tracker_tab;
        commands.entity(tab_ent).with_children(|bar| {
            for (tab, label) in [
                (TrackerTab::Active, format!("Đang làm ({n_active})")),
                (TrackerTab::Available, format!("Chưa nhận ({n_avail})")),
            ] {
                let selected = active_tab == tab;
                let bg = if selected {
                    TRK_BTN_BG
                } else {
                    Color::NONE
                };
                let fg = if selected {
                    TRK_TEXT_GOLD
                } else {
                    TRK_TEXT_MUTED
                };
                bar.spawn((
                    Node {
                        flex_grow: 1.0,
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        border: if tab == TrackerTab::Active {
                            UiRect::right(Val::Px(1.0))
                        } else {
                            UiRect::ZERO
                        },
                        ..default()
                    },
                    BackgroundColor(bg),
                    BorderColor::all(TRK_DIVIDER),
                    QuestTrackerBtn {
                        kind: TrackerBtnKind::SelectTab(tab),
                        hover_style: false,
                        was_hot: false,
                    },
                ))
                .with_children(|b| {
                    b.spawn(BitmapText::label(label, 11.0, fg));
                });
            }
        });
    }

    if let Ok((popup_ent, children, _)) = popup_q.single_mut() {
        if let Some(ch) = children {
            for c in ch.iter() {
                commands.entity(c).despawn();
            }
        }
        let Some(popup) = state.tp_popup.clone() else {
            return;
        };
        commands.entity(popup_ent).with_children(|p| {
            p.spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                padding: UiRect::bottom(Val::Px(3.0)),
                border: UiRect::bottom(Val::Px(1.0)),
                ..default()
            })
            .insert(BorderColor::all(TRK_DIVIDER))
            .with_children(|hdr| {
                hdr.spawn(BitmapText::label(
                    if popup.use_teleport {
                        "Chọn điểm Đến ngay"
                    } else {
                        "Chọn điểm Đến"
                    },
                    11.5,
                    TRK_TEXT_GOLD,
                ));
                spawn_trk_action_btn(hdr, "X", TrackerBtnKind::CloseTpPopup, 18.0, 5.0);
            });

            for choice in popup.choices {
                let enabled = popup.use_teleport || choice.local_coord.is_some();
                if !enabled {
                    continue;
                }
                p.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        padding: UiRect::axes(Val::Px(6.0), Val::Px(4.0)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        border: UiRect::all(Val::Px(1.0)),
                        ..default()
                    },
                    BackgroundColor(TRK_BTN_BG),
                    BorderColor::all(TRK_BTN_BORDER),
                    QuestTrackerBtn {
                        kind: TrackerBtnKind::ConfirmTpChoice {
                            title: popup.quest_title.clone(),
                            choice_idx: choice.choice_idx,
                            use_teleport: popup.use_teleport,
                            local_coord: choice.local_coord,
                        },
                        hover_style: true,
                        was_hot: false,
                    },
                ))
                .with_children(|b| {
                    b.spawn(BitmapText::label(choice.label, 11.0, TRK_TEXT_CREAM));
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn quest_state_commit_incoming_marks_dirty() {
        let mut st = QuestJournalState::default();
        st.tracker_dirty = false;
        st.push_incoming_quest("active|Nhiệm vụ A|Ba Lăng|Nói chuyện với Dã Tẩu");
        st.push_incoming_note("Ghi chú 1");
        st.commit_incoming();
        assert!(st.dirty);
        assert!(st.tracker_dirty);
        assert_eq!(st.entries.len(), 1);
        assert_eq!(st.notes, vec!["Ghi chú 1"]);
    }

    #[test]
    fn sect_quest_hidden_until_level_met() {
        let q10 = ClientQuestEntry {
            status: "active".into(),
            title: "Nhiệm vụ Võ Đang cấp 10".into(),
            location: "Đạo Nhất Chân Nhân — Võ Đang Sơn (200, 200)".into(),
            desc: "Đang thực hiện.".into(),
        };
        let q20_locked = ClientQuestEntry {
            status: "locked".into(),
            title: "Nhiệm vụ Võ Đang cấp 20".into(),
            location: "Diêu Thạch Môn — Võ Đang Sơn (205, 198)".into(),
            desc: "Cần đạt cấp 20 (hiện cấp 10). Gặp Diêu Thạch Môn.".into(),
        };
        let q90_repute_locked = ClientQuestEntry {
            status: "locked".into(),
            title: "Nhiệm vụ Võ Đang cấp 90".into(),
            location: "Lý Thiên Mục — Võ Đang Sơn (210, 190)".into(),
            desc: "Cần danh vọng cấp 5 (240 điểm) để nhận nhiệm vụ.".into(),
        };
        let q_done = ClientQuestEntry {
            status: "done".into(),
            title: "Nhiệm vụ Võ Đang cấp 10".into(),
            location: "".into(),
            desc: "".into(),
        };
        let entries = vec![q10.clone(), q20_locked, q90_repute_locked.clone(), q_done.clone()];

        let track = visible_tracker_entries(&entries, TrackerMode::Track);
        assert_eq!(track.len(), 2);
        assert_eq!(track[0].title, q10.title);
        assert_eq!(track[1].title, q90_repute_locked.title);

        let journal = visible_tracker_entries(&entries, TrackerMode::Journal);
        assert_eq!(journal.len(), 3);
        assert_eq!(journal[0].title, q10.title);
        assert_eq!(journal[1].title, q90_repute_locked.title);
        assert_eq!(journal[2].status, q_done.status);
    }

    #[test]
    fn toggle_card_collapse_is_independent_per_quest() {
        let mut st = QuestJournalState::default();
        st.tracker_dirty = false;
        toggle_card_collapse(&mut st, "Nhiệm vụ Võ Đang cấp 10");
        assert!(st.tracker_dirty);
        assert!(st.collapsed_quests.contains("Nhiệm vụ Võ Đang cấp 10"));
        assert!(!st.collapsed_quests.contains("Nhiệm vụ Long Ngũ"));

        st.tracker_dirty = false;
        toggle_card_collapse(&mut st, "Nhiệm vụ Võ Đang cấp 10");
        assert!(st.tracker_dirty);
        assert!(!st.collapsed_quests.contains("Nhiệm vụ Võ Đang cấp 10"));
    }

    #[test]
    fn extract_coord_matches_current_map_only() {
        let loc = "Long Ngũ — Ba Lăng Huyện (202, 198)";
        assert_eq!(extract_coord_for_map(loc, "Ba Lăng Huyện"), Some((202, 198)));
        assert_eq!(extract_coord_for_map(loc, "Biện Kinh"), None);
        assert_eq!(
            extract_coord_for_map("Cửa vào Tổng Trại: Ngũ Độc Giáo ( 180 / 210 )", "Ngũ Độc Giáo"),
            Some((180, 210))
        );
        assert_eq!(extract_coord_for_map("Không có tọa độ", "Ba Lăng Huyện"), None);
        assert_eq!(
            extract_coord_for_map("Đánh quái tại Phục Ngưu Sơn Tây (190, 200)", "Phục Ngưu Sơn"),
            None
        );
        assert_eq!(
            extract_coord_for_map("Đánh quái tại Phục Ngưu Sơn Tây (190, 200)", "Phục Ngưu Sơn Tây"),
            Some((190, 200))
        );
        assert_eq!(
            extract_coord_for_map(
                "Đường Chủ Thiên Nhẫn — Thiên Nhẫn Giáo (Tầng 3) (205, 197)",
                "Thiên Nhẫn Giáo (Tầng 3)"
            ),
            Some((205, 197))
        );
        assert_eq!(
            extract_coord_for_map(
                "Thiên Vương Tả Sứ — Tiền Điện (Thiên Vương) (201, 198)",
                "Tiền Điện"
            ),
            Some((201, 198))
        );
        assert_eq!(
            extract_coord_for_map(
                "Tang Châu — Mặc Thù Trại (Ngũ Độc) (199, 199)",
                "Mặc Thù Trại"
            ),
            Some((199, 199))
        );
        assert_eq!(
            extract_coord_for_map(
                "Hộ Pháp — Thiên Nhẫn Giáo (Ngoài) (200, 199)",
                "Thiên Nhẫn Giáo"
            ),
            Some((200, 199))
        );
    }

    #[test]
    fn has_shenxingfu_detects_exact_item_tuple() {
        let mut inv = crate::inv_ui::InventoryState::default();
        assert!(!has_shenxingfu(&inv));

        // Different magic script item must not match.
        inv.bag.push(crate::inv_ui::ClientItem {
            genre: 6,
            detail: 1,
            particular: 999,
            ..default()
        });
        assert!(!has_shenxingfu(&inv));

        // Exact Thần Hành Phù (6, 1, 1266) matches.
        inv.bag.push(crate::inv_ui::ClientItem {
            genre: 6,
            detail: 1,
            particular: 1266,
            ..default()
        });
        assert!(has_shenxingfu(&inv));
    }

    #[test]
    fn extract_any_coord_parses_comma_and_slash() {
        assert_eq!(
            extract_any_coord("Long Ngũ — Ba Lăng Huyện (202, 198)"),
            Some((202, 198))
        );
        assert_eq!(
            extract_any_coord("Cửa vào: Ngũ Độc Giáo ( 180 / 210 )"),
            Some((180, 210))
        );
        assert_eq!(extract_any_coord("Ghi chú (không phải tọa độ)"), None);
        assert_eq!(extract_any_coord("Không có tọa độ"), None);
    }

    #[test]
    fn tracker_tabs_separate_in_progress_and_available_quests() {
        let active_q = ClientQuestEntry {
            status: "active".into(),
            title: "Nhiệm vụ Thiên Vương Bang cấp 10".into(),
            location: "Thiên Vương Đảo".into(),
            desc: "Đang làm".into(),
        };
        let datau_ready = ClientQuestEntry {
            status: "ready".into(),
            title: "Nhiệm vụ Dã Tẩu (Chuỗi 5)".into(),
            location: "Dã Tẩu — Ba Lăng Huyện (200, 200)".into(),
            desc: "Nhận thưởng".into(),
        };
        let longwu_step = ClientQuestEntry {
            status: "ready".into(),
            title: "Sơ nhập Long Ngũ: Quay về báo cáo Long Ngũ".into(),
            location: "Long Ngũ — Ba Lăng Huyện (202, 198)".into(),
            desc: "Báo cáo".into(),
        };
        let longwu_start = ClientQuestEntry {
            status: "ready".into(),
            title: "Sơ nhập Long Ngũ: Nhận nhiệm vụ Sơ nhập".into(),
            location: "Long Ngũ — Ba Lăng Huyện (202, 198)".into(),
            desc: "Nhận nhiệm vụ".into(),
        };
        let khinh_cong = ClientQuestEntry {
            status: "ready".into(),
            title: "Nhiệm vụ Khinh Công (Võ Sư)".into(),
            location: "Võ Sư — Ba Lăng Huyện (208, 186)".into(),
            desc: "Học khinh công".into(),
        };
        let hidden_lv20 = ClientQuestEntry {
            status: "locked".into(),
            title: "Nhiệm vụ Thiên Vương Bang cấp 20".into(),
            location: "Thiên Vương Đảo".into(),
            desc: "Cần đạt cấp 20 (hiện cấp 11).".into(),
        };
        let entries = vec![active_q, datau_ready, longwu_step, longwu_start, khinh_cong, hidden_lv20];

        let act = visible_tracker_entries_for_tab(&entries, TrackerMode::Track, TrackerTab::Active);
        assert_eq!(act.len(), 3);
        assert!(act.iter().any(|q| q.title.contains("Thiên Vương Bang cấp 10")));
        assert!(act.iter().any(|q| q.title.contains("Dã Tẩu")));
        assert!(act.iter().any(|q| q.title.contains("Quay về báo cáo Long Ngũ")));

        let avail =
            visible_tracker_entries_for_tab(&entries, TrackerMode::Track, TrackerTab::Available);
        assert_eq!(avail.len(), 2);
        assert!(avail.iter().any(|q| q.title.contains("Nhận nhiệm vụ Sơ nhập")));
        assert!(avail.iter().any(|q| q.title.contains("Khinh Công")));
    }

    #[test]
    fn extract_teleport_choices_parses_metal_sect_options() {
        let loc = "Thiếu Lâm: Ba Lăng Huyện (210, 195) · Thiên Vương Bang: Ba Lăng Huyện (198, 204)";
        let choices = extract_teleport_choices(loc, "Ba Lăng Huyện");
        assert_eq!(choices.len(), 2);
        assert_eq!(choices[0].choice_idx, 0);
        assert_eq!(choices[0].label, "Thiếu Lâm (210, 195)");
        assert_eq!(choices[0].local_coord, Some((210, 195)));
        assert_eq!(choices[1].choice_idx, 1);
        assert_eq!(choices[1].label, "Thiên Vương Bang (198, 204)");
        assert_eq!(choices[1].local_coord, Some((198, 204)));
    }

    #[test]
    fn extract_npc_highlights_parses_standard_and_doorway_formats() {
        assert_eq!(
            extract_npc_highlights("Long Ngũ — Ba Lăng Huyện (202, 198)"),
            vec!["Long Ngũ"]
        );
        assert_eq!(
            extract_npc_highlights(
                "Cửa vào Tiền Điện: Thiên Vương Đảo (201, 198) — vào trong gặp Thiên Vương Tả Sứ"
            ),
            vec!["Thiên Vương Tả Sứ"]
        );
        assert_eq!(
            extract_npc_highlights(
                "Thiếu Lâm: Ba Lăng Huyện (210, 195) · Thiên Vương Bang: Ba Lăng Huyện (198, 204)"
            ),
            vec!["Thiếu Lâm", "Thiên Vương Bang"]
        );
        assert!(extract_npc_highlights("Bãi quái — Vũ Di Sơn (145, 183)").is_empty());
    }

    #[test]
    fn compute_highlight_spans_colors_npc_and_coords_not_progress() {
        let text = "Gặp Long Ngũ tại Ba Lăng Huyện (202, 198) (3/7)";
        let npcs = vec!["Long Ngũ".to_string()];
        let spans = compute_highlight_spans(text, TRK_TEXT_CREAM, &npcs, true);
        let color_at = |target_sub: &str| {
            let byte_off = text.find(target_sub).unwrap();
            let char_off = text[..byte_off].chars().count();
            let mut cur = TRK_TEXT_CREAM;
            for &(idx, col) in &spans {
                if idx <= char_off {
                    cur = col;
                }
            }
            cur
        };
        assert_eq!(color_at("Long Ngũ"), TRK_NPC_COLOR);
        assert_eq!(color_at("(202, 198)"), TRK_COORD_COLOR);
        assert_eq!(color_at("(3/7)"), TRK_TEXT_CREAM);
    }

    #[test]
    fn commit_incoming_auto_switches_to_active_tab_on_quest_accept() {
        let mut st = QuestJournalState::default();
        st.tracker_tab = TrackerTab::Available;
        st.push_incoming_quest("ready|Nhiệm vụ Thiên Vương Bang cấp 10|Thiên Vương Đảo|Nhận nhiệm vụ.");
        st.commit_incoming();
        assert_eq!(st.tracker_tab, TrackerTab::Available);

        st.push_incoming_quest("active|Nhiệm vụ Thiên Vương Bang cấp 10|Cửa vào Sơn Động Thiên Vương Đảo: Thiên Vương Đảo (200, 195)|Tìm Kê Huyết Thạch.");
        st.commit_incoming();
        assert_eq!(st.tracker_tab, TrackerTab::Active);
        assert!(st.tracker_dirty);
        assert!(st.tracker_aux_dirty);
    }

    #[test]
    fn active_tab_stays_empty_without_suggestions_when_no_quest_in_progress() {
        let avail_q = ClientQuestEntry {
            status: "ready".into(),
            title: "Nhiệm vụ Khinh Công (Võ Sư)".into(),
            location: "Võ Sư — Ba Lăng Huyện (208, 186)".into(),
            desc: "Học khinh công.".into(),
        };
        let entries = vec![avail_q];
        let shown =
            visible_tracker_entries_for_tab(&entries, TrackerMode::Track, TrackerTab::Active);
        assert!(shown.is_empty());
        let avail =
            visible_tracker_entries_for_tab(&entries, TrackerMode::Track, TrackerTab::Available);
        assert_eq!(avail.len(), 1);
    }

    #[test]
    fn extract_npc_highlights_ignores_nested_doorway_prefix() {
        let loc = "Thiên Vương Đảo Sơn Động: Cửa vào Sơn Động Thiên Vương Đảo: Thiên Vương Đảo (200, 195)";
        let npcs = extract_npc_highlights(loc);
        assert!(!npcs.iter().any(|n| n.starts_with("Cửa vào")));
        let spans = compute_highlight_spans(loc, TRK_TEXT_MUTED, &npcs, true);
        let coord_byte = loc.find("(200, 195)").unwrap();
        let coord_char = loc[..coord_byte].chars().count();
        let mut cur = TRK_TEXT_MUTED;
        for &(idx, col) in &spans {
            if idx <= coord_char {
                cur = col;
            }
        }
        assert_eq!(cur, TRK_COORD_COLOR);
    }

    #[test]
    fn extract_all_coords_for_map_parses_comma_separated_list() {
        let loc = "Quái giữ Họa Mi thảo: Phục Ngưu Sơn Đông (202, 207), (217, 191), (217, 198), (225, 186), (225, 205), (227, 216)";
        let coords = extract_all_coords_for_map(loc, "Phục Ngưu Sơn Đông");
        assert_eq!(
            coords,
            vec![
                (202, 207),
                (217, 191),
                (217, 198),
                (225, 186),
                (225, 205),
                (227, 216),
            ]
        );
        assert_eq!(
            extract_coord_for_map(loc, "Phục Ngưu Sơn Đông"),
            Some((202, 207))
        );
        assert!(extract_all_coords_for_map(loc, "Võ Đang Sơn").is_empty());
    }

    #[test]
    #[cfg_attr(no_client_data, ignore = "cần data/client")]
    fn quest_layout_matches_shxt_2006_ini() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/client");
        let files = Files::scan(&root);
        let layout = QuestLayout::load(&files);
        assert_eq!((layout.main.w, layout.main.h), (433.0, 300.0));
        assert_eq!((layout.page.w, layout.page.h), (397.0, 255.0));
        assert_eq!((layout.close.rect.x, layout.close.rect.y, layout.close.rect.w, layout.close.rect.h), (209.0, 277.0, 205.0, 19.0));
        assert_eq!((layout.bulletin.rect.x, layout.bulletin.rect.w), (19.0, 133.0));
        assert_eq!((layout.system.rect.x, layout.system.rect.w), (152.0, 129.0));
        assert_eq!((layout.personal.rect.x, layout.personal.rect.w), (281.0, 129.0));
        assert_eq!((layout.delete.rect.x, layout.delete.rect.y, layout.delete.rect.w), (1.0, 235.0, 191.0));
        assert_eq!((layout.save.rect.x, layout.save.rect.y, layout.save.rect.w), (1.0, 235.0, 191.0));
    }
}
