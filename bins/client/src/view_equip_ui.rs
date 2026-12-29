//! View-other-player equipment window (`data/client/ui/ui3/khan_doi_phuong_ngoan_gia_trang_bi.ini`).
//!
//! Wire protocol from gameserver (`c2sViewEquip` `0x080f31d0`, `SendEquipItemInfo` `0x080c2560`):
//! - `equip_view_begin <player_id> <wire_name> <level> <series> <sex> <world_stat> <pk_display> <mate_wire_name>`
//! - `equip_view_item <slot> <item_protocol_fields...>`
//! - `equip_view_end`
//!
//! Snapshots are committed atomically on `equip_view_end`.

use bevy::prelude::*;

use crate::bitmap_font::BitmapText;
use crate::files::Files;
use crate::inv_ui::ClientItem;
use crate::ui::{load_spr_frames, parse_ini, Rect4};
use crate::ui_manager::UiLayer;

/// Original SHXT 2006 slot section names in `khan_doi_phuong_ngoan_gia_trang_bi.ini`.
pub const SLOT_SECTIONS: [&str; 11] = [
    "Cap",
    "Weapon",
    "Necklace",
    "Bangle",
    "Cloth",
    "Sash",
    "Ring1",
    "Ring2",
    "Pendant",
    "Shoes",
    "Horse",
];

pub const MALE_BG_SPR: &str = r"\spr\ui3\trang_thai_du_trang_bi\khan_doi_phuong_trang_bi-nam.spr";
pub const FEMALE_BG_SPR: &str = r"\spr\ui3\trang_thai_du_trang_bi\khan_doi_phuong_trang_bi-nu.spr";
pub const CLOSE_BTN_SPR: &str = r"\spr\ui3\ky_nang\ky_nang-quan_be.spr";

const LAYOUT_INI_PATH: &str = r"\ui\ui3\khan_doi_phuong_ngoan_gia_trang_bi.ini";
const SCALE: f32 = 1.0;

#[derive(Clone, Debug, Default)]
pub struct ViewEquipLayout {
    pub male_window: Rect4,
    pub female_window: Rect4,
    pub slots: [Rect4; 11],
    pub name_rect: Rect4,
    pub pk_rect: Rect4,
    pub world_rank_rect: Rect4,
    pub mate_rect: Rect4,
    pub close_rect: Rect4,
}

fn rect_of(sec: Option<&crate::ui::Section>) -> Rect4 {
    let Some(s) = sec else {
        return Rect4 { x: 0.0, y: 0.0, w: 0.0, h: 0.0 };
    };
    let get = |key: &str| {
        s.keys
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .and_then(|(_, v)| v.parse().ok())
            .unwrap_or(0.0)
    };
    Rect4 {
        x: get("Left"),
        y: get("Top"),
        w: get("Width"),
        h: get("Height"),
    }
}

impl ViewEquipLayout {
    pub fn parse(ini_text: &str) -> Self {
        let secs = parse_ini(ini_text);
        let find = |name: &str| secs.iter().find(|s| s.name.eq_ignore_ascii_case(name));
        let slots = std::array::from_fn(|i| rect_of(find(SLOT_SECTIONS[i])));
        Self {
            male_window: rect_of(find("Male")),
            female_window: rect_of(find("Female")),
            slots,
            name_rect: rect_of(find("Name")),
            pk_rect: rect_of(find("PKValue")),
            world_rank_rect: rect_of(find("WorldRank")),
            mate_rect: rect_of(find("MateName")),
            close_rect: rect_of(find("Close")),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ViewedEquipItem {
    pub slot: usize,
    pub raw_fields: String,
    pub parsed: Option<ClientItem>,
}

impl ViewedEquipItem {
    /// Build a tooltip string for hovering this equipped item.
    pub fn tooltip_text(&self) -> String {
        if let Some(it) = &self.parsed {
            let mut lines = vec![format!("{} (Cấp {})", it.name, it.level)];
            for &(attr_id, val) in &it.magic {
                if attr_id != 0 {
                    lines.push(format!("Thuộc tính #{attr_id}: {val}"));
                }
            }
            lines.join("\n")
        } else {
            format!("{}: {}", SLOT_SECTIONS.get(self.slot).copied().unwrap_or("Ô"), self.raw_fields)
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ViewedPlayerEquip {
    pub player_id: u32,
    pub name: String,
    pub level: i32,
    pub series: u8,
    pub sex: i32,
    pub world_stat: i32,
    pub pk_display: i32,
    pub mate_name: String,
    pub items: Vec<ViewedEquipItem>,
}

#[derive(Resource, Default, Debug)]
pub struct ViewEquipState {
    pub open: bool,
    pub current: Option<ViewedPlayerEquip>,
    pub hovered_slot: Option<usize>,
    building: Option<ViewedPlayerEquip>,
}

#[derive(Resource, Default)]
pub struct ViewEquipAssets {
    pub male_bg: Option<Handle<Image>>,
    pub female_bg: Option<Handle<Image>>,
    pub close_frames: Vec<Handle<Image>>,
}

#[derive(Component)]
pub struct ViewEquipRoot;

#[derive(Component)]
pub struct ViewEquipBg;

#[derive(Component, Clone, Copy)]
pub struct ViewEquipSlot(pub usize);

#[derive(Component, Clone, Copy)]
pub struct ViewEquipSlotIcon(pub usize);

#[derive(Component)]
pub struct ViewEquipCloseBtn;

#[derive(Component)]
pub enum ViewEquipLabel {
    Name,
    Pk,
    WorldRank,
    Mate,
}

#[derive(Component)]
pub struct ViewEquipTooltip;

#[derive(Component)]
pub struct ViewEquipTooltipText;

fn decode_wire(s: &str) -> String {
    if s == "-" {
        String::new()
    } else {
        s.replace('_', " ")
    }
}

impl ViewEquipState {
    pub fn close(&mut self) {
        self.open = false;
        self.hovered_slot = None;
        self.building = None;
    }

    pub fn item_in_slot(&self, slot: usize) -> Option<&ViewedEquipItem> {
        self.current.as_ref()?.items.iter().find(|it| it.slot == slot)
    }

    /// Parse one server line. Returns `true` when consumed by view-equip.
    pub fn handle_line(&mut self, line: &str) -> bool {
        let mut parts = line.split_whitespace();
        let Some(verb) = parts.next() else {
            return false;
        };
        match verb {
            "equip_view_begin" => {
                let (
                    Some(pid),
                    Some(name),
                    Some(level),
                    Some(series),
                    Some(sex),
                    Some(world_stat),
                    Some(pk_display),
                    Some(mate),
                ) = (
                    parts.next().and_then(|s| s.parse::<u32>().ok()),
                    parts.next(),
                    parts.next().and_then(|s| s.parse::<i32>().ok()),
                    parts.next().and_then(|s| s.parse::<u8>().ok()),
                    parts.next().and_then(|s| s.parse::<i32>().ok()),
                    parts.next().and_then(|s| s.parse::<i32>().ok()),
                    parts.next().and_then(|s| s.parse::<i32>().ok()),
                    parts.next(),
                )
                else {
                    self.building = None;
                    return true;
                };
                self.building = Some(ViewedPlayerEquip {
                    player_id: pid,
                    name: decode_wire(name),
                    level,
                    series,
                    sex,
                    world_stat,
                    pk_display: if pk_display < 5 { 0 } else { pk_display.clamp(5, 10) },
                    mate_name: decode_wire(mate),
                    items: Vec::new(),
                });
                true
            }
            "equip_view_item" => {
                let Some(slot) = parts.next().and_then(|s| s.parse::<usize>().ok()) else {
                    self.building = None;
                    return true;
                };
                if slot >= 11 {
                    self.building = None;
                    return true;
                }
                let field_tokens: Vec<&str> = parts.collect();
                let parsed = ClientItem::parse_fields(&field_tokens);
                let raw_fields = field_tokens.join(" ");
                if let Some(b) = self.building.as_mut() {
                    b.items.push(ViewedEquipItem { slot, raw_fields, parsed });
                }
                true
            }
            "equip_view_end" => {
                if let Some(done) = self.building.take() {
                    self.current = Some(done);
                    self.hovered_slot = None;
                    self.open = true;
                }
                true
            }
            _ => false,
        }
    }
}

fn px(v: f32) -> Val {
    Val::Px(v * SCALE)
}

/// Spawn the SHXT 2006 view-other-player equipment window.
pub fn spawn_view_equip_ui(commands: &mut Commands, files: &Files, images: &mut Assets<Image>) {
    let layout = files
        .text(LAYOUT_INI_PATH)
        .map(|t| ViewEquipLayout::parse(&t))
        .unwrap_or_default();
    let male_bg = load_spr_frames(files, images, MALE_BG_SPR).into_iter().next();
    let female_bg = load_spr_frames(files, images, FEMALE_BG_SPR).into_iter().next();
    let close_frames = load_spr_frames(files, images, CLOSE_BTN_SPR);
    let bg_handle = male_bg.clone().or_else(|| female_bg.clone());
    let win = if layout.male_window.w > 0.0 {
        layout.male_window
    } else {
        Rect4 { x: 297.0, y: 80.0, w: 205.0, h: 448.0 }
    };
    let close_img = close_frames.first().cloned();
    commands.insert_resource(ViewEquipAssets { male_bg, female_bg, close_frames });

    let label = |parent: &mut ChildSpawnerCommands, r: Rect4, tag: ViewEquipLabel| {
        parent.spawn((
            BitmapText::label("", 12.0, Color::srgb_u8(255, 250, 180)),
            Node {
                position_type: PositionType::Absolute,
                left: px(r.x),
                top: px(r.y),
                width: px(r.w.max(24.0)),
                height: px(r.h.max(14.0)),
                ..default()
            },
            tag,
        ));
    };

    commands
        .spawn((
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                left: px(win.x),
                top: px(win.y),
                width: px(win.w),
                height: px(win.h),
                ..default()
            },
            ZIndex(UiLayer::POPUP),
            BackgroundColor(Color::srgba(0.10, 0.08, 0.06, 0.94)),
            ViewEquipRoot,
        ))
        .with_children(|root| {
            if let Some(bg) = bg_handle {
                root.spawn((
                    ImageNode::new(bg),
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(0.0),
                        top: Val::Px(0.0),
                        width: px(win.w),
                        height: px(win.h),
                        ..default()
                    },
                    ViewEquipBg,
                ));
            }
            label(root, layout.name_rect, ViewEquipLabel::Name);
            label(root, layout.pk_rect, ViewEquipLabel::Pk);
            label(root, layout.world_rank_rect, ViewEquipLabel::WorldRank);
            label(root, layout.mate_rect, ViewEquipLabel::Mate);

            for (slot, r) in layout.slots.iter().enumerate() {
                root.spawn((
                    Interaction::None,
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(r.x),
                        top: px(r.y),
                        width: px(r.w),
                        height: px(r.h),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.0)),
                    ViewEquipSlot(slot),
                ))
                .with_children(|cell| {
                    cell.spawn((
                        Node {
                            width: px(r.w.min(48.0)),
                            height: px(r.h.min(48.0)),
                            display: Display::None,
                            ..default()
                        },
                        ImageNode::default(),
                        ViewEquipSlotIcon(slot),
                    ));
                });
            }

            let mut close_cmd = root.spawn((
                Interaction::None,
                Node {
                    position_type: PositionType::Absolute,
                    left: px(layout.close_rect.x),
                    top: px(layout.close_rect.y),
                    width: px(layout.close_rect.w.max(40.0)),
                    height: px(layout.close_rect.h.max(20.0)),
                    ..default()
                },
                ViewEquipCloseBtn,
            ));
            if let Some(img) = close_img {
                close_cmd.insert(ImageNode::new(img));
            }

            root.spawn((
                Node {
                    display: Display::None,
                    position_type: PositionType::Absolute,
                    left: px(win.w + 6.0),
                    top: px(120.0),
                    max_width: px(220.0),
                    padding: UiRect::all(px(6.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.08, 0.07, 0.05, 0.96)),
                ViewEquipTooltip,
            ))
            .with_children(|tip| {
                tip.spawn((
                    BitmapText::label("", 12.0, Color::srgb_u8(255, 250, 200)),
                    ViewEquipTooltipText,
                ));
            });
        });
}

/// Handle `Esc`, close button click, and slot hover for tooltips.
pub fn update_view_equip_ui(
    keys: Res<ButtonInput<KeyCode>>,
    mut state: ResMut<ViewEquipState>,
    close_q: Query<&Interaction, (With<ViewEquipCloseBtn>, Changed<Interaction>)>,
    slot_q: Query<(&ViewEquipSlot, &Interaction)>,
) {
    if !state.open {
        return;
    }
    if keys.just_pressed(KeyCode::Escape) {
        state.close();
        return;
    }
    if close_q.iter().any(|i| *i == Interaction::Pressed) {
        state.close();
        return;
    }
    state.hovered_slot = slot_q
        .iter()
        .find(|(_, i)| matches!(**i, Interaction::Hovered | Interaction::Pressed))
        .map(|(s, _)| s.0);
}

/// Synchronize ECS widgets with `ViewEquipState`.
pub fn sync_view_equip_ui(
    state: Res<ViewEquipState>,
    assets: Option<Res<ViewEquipAssets>>,
    files: Option<Res<Files>>,
    mut images: ResMut<Assets<Image>>,
    mut root_q: Query<&mut Node, With<ViewEquipRoot>>,
    mut bg_q: Query<&mut ImageNode, (With<ViewEquipBg>, Without<ViewEquipSlotIcon>)>,
    mut label_q: Query<(&ViewEquipLabel, &mut BitmapText), Without<ViewEquipTooltipText>>,
    mut icon_q: Query<(&ViewEquipSlotIcon, &mut Node, &mut ImageNode), (Without<ViewEquipRoot>, Without<ViewEquipBg>, Without<ViewEquipTooltip>)>,
    mut tip_q: Query<&mut Node, (With<ViewEquipTooltip>, Without<ViewEquipRoot>, Without<ViewEquipSlotIcon>)>,
    mut tip_text_q: Query<&mut BitmapText, (With<ViewEquipTooltipText>, Without<ViewEquipLabel>)>,
) {
    let display = if state.open { Display::Flex } else { Display::None };
    for mut node in &mut root_q {
        if node.display != display {
            node.display = display;
        }
    }
    if !state.open {
        return;
    }
    let Some(cur) = state.current.as_ref() else {
        return;
    };
    if let Some(assets) = assets {
        let want = if cur.sex == 1 {
            assets.female_bg.clone().or_else(|| assets.male_bg.clone())
        } else {
            assets.male_bg.clone().or_else(|| assets.female_bg.clone())
        };
        if let Some(handle) = want {
            for mut img in &mut bg_q {
                if img.image != handle {
                    img.image = handle.clone();
                }
            }
        }
    }
    for (tag, mut text) in &mut label_q {
        let want = match tag {
            ViewEquipLabel::Name => format!("{} (C{})", cur.name, cur.level),
            ViewEquipLabel::Pk => format!("{}", cur.pk_display),
            ViewEquipLabel::WorldRank => format!("{}", cur.world_stat),
            ViewEquipLabel::Mate => cur.mate_name.clone(),
        };
        if text.text != want {
            text.text = want;
        }
    }
    for (slot_tag, mut node, mut img) in &mut icon_q {
        if let Some(item) = state.item_in_slot(slot_tag.0) {
            if let (Some(parsed), Some(files)) = (item.parsed.as_ref(), files.as_deref()) {
                if !parsed.icon.is_empty() {
                    if let Some(handle) = load_spr_frames(files, &mut images, &parsed.icon).into_iter().next() {
                        img.image = handle;
                        node.display = Display::Flex;
                        continue;
                    }
                }
            }
            node.display = Display::Flex;
        } else {
            node.display = Display::None;
        }
    }
    let tip_text = state
        .hovered_slot
        .and_then(|s| state.item_in_slot(s))
        .map(ViewedEquipItem::tooltip_text);
    for mut node in &mut tip_q {
        node.display = if tip_text.is_some() { Display::Flex } else { Display::None };
    }
    if let Some(want) = tip_text {
        for mut txt in &mut tip_text_q {
            if txt.text != want {
                txt.text = want.clone();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_atomic_equip_view_snapshot() {
        let mut st = ViewEquipState::default();
        assert!(st.handle_line("equip_view_begin 42 Tieu_Phong 80 0 0 3 7 A_Chau"));
        assert!(!st.open);
        assert!(st.handle_line("equip_view_item 2 0 1 0 100 0 0"));
        assert!(st.handle_line("equip_view_end"));
        assert!(st.open);
        let cur = st.current.as_ref().unwrap();
        assert_eq!(cur.player_id, 42);
        assert_eq!(cur.name, "Tieu Phong");
        assert_eq!(cur.level, 80);
        assert_eq!(cur.pk_display, 7);
        assert_eq!(cur.mate_name, "A Chau");
        assert_eq!(cur.items.len(), 1);
        assert_eq!(cur.items[0].slot, 2);
        assert!(cur.items[0].tooltip_text().contains("Necklace"));

        // Malformed begin must not overwrite previous complete snapshot.
        assert!(st.handle_line("equip_view_begin broken"));
        assert!(st.handle_line("equip_view_end"));
        assert_eq!(st.current.as_ref().unwrap().player_id, 42);

        // PK < 5 clamps to 0.
        assert!(st.handle_line("equip_view_begin 99 Doan_Du 50 2 0 0 4 -"));
        assert!(st.handle_line("equip_view_end"));
        assert_eq!(st.current.as_ref().unwrap().pk_display, 0);
        assert_eq!(st.current.as_ref().unwrap().mate_name, "");
    }

    #[cfg_attr(no_client_data, ignore = "cần data/client")]
    #[test]
    fn loads_shxt_view_equip_layout_and_spr_files() {
        let client_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/client");
        let text = std::fs::read_to_string(
            client_dir.join("ui/ui3/khan_doi_phuong_ngoan_gia_trang_bi.ini"),
        )
        .expect("view equip ini");
        let layout = ViewEquipLayout::parse(&text);
        assert_eq!(layout.male_window.w, 205.0);
        assert_eq!(layout.male_window.h, 448.0);
        assert_eq!(layout.female_window.w, 205.0);
        for r in layout.slots {
            assert!(r.w > 0.0 && r.h > 0.0);
        }
        assert!(layout.close_rect.w > 0.0);

        for rel in [
            "spr/ui3/trang_thai_du_trang_bi/khan_doi_phuong_trang_bi-nam.spr",
            "spr/ui3/trang_thai_du_trang_bi/khan_doi_phuong_trang_bi-nu.spr",
            "spr/ui3/ky_nang/ky_nang-quan_be.spr",
        ] {
            let bytes = std::fs::read(client_dir.join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"));
            let spr = jx_spr::decode(&bytes).unwrap_or_else(|e| panic!("decode {rel}: {e:?}"));
            assert!(spr.width > 0 && spr.height > 0, "{rel} empty size");
            assert!(spr.frame(0).is_some(), "{rel} missing frame 0");
        }
    }
}
