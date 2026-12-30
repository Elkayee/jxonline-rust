//! Auto-Play settings panel UI extracted from `p0_ui.rs` (#917).
//!
//! Preserves exact SHXT `UiAutoPlay.ini` coordinates, sprites, and behavior while
//! composing `ui_kit` primitives (`UiWindow`, `TabBarState`, `wheel_line_delta`).

use bevy::input::mouse::MouseWheel;
use bevy::prelude::*;

use crate::bitmap_font::{Align, BitmapText};
use crate::files::Files;
use crate::p0_ui::{
    spawn_btn, AutoPlayTab, P0Btn, P0PanelRoot, P0State, BTN_ACTIVE, BTN_BG, BTN_DANGER, BTN_GOLD,
    PANEL_BG, PANEL_BORDER, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED,
};
use crate::ui::{load_spr_frame, load_spr_frames, Ini, Rect4};
use crate::ui_kit::{wheel_line_delta, TabBarState, UiWindow};
use crate::ui_manager::{UiLayer, UiLayoutMetrics, UiPointerState, UiSurface, UiSurfaceKind};
use crate::hud_ui::SkillCatalog;
use jx_auto::PickupFilter;

pub const AUTO_PANEL_SIZE: Vec2 = Vec2::new(312.0, 464.0);
const AUTO_SCROLL_STEP_PX: f32 = 28.0;

pub fn auto_is_bare_at(p: Vec2) -> bool {
    if p.x < 0.0 || p.y < 0.0 || p.x >= AUTO_PANEL_SIZE.x || p.y >= AUTO_PANEL_SIZE.y {
        return false;
    }
    let inside = |x: f32, y: f32, w: f32, h: f32| p.x >= x && p.x < x + w && p.y >= y && p.y < y + h;
    !(inside(9.0, 39.0, 294.0, 24.0)
        || inside(8.0, 68.0, 296.0, 358.0)
        || inside(12.0, 432.0, 288.0, 26.0))
}

#[derive(Component)]
pub struct AutoSettingsPanelRoot;

#[derive(Component)]
pub struct AutoPageScroll;

#[derive(Clone, Debug)]
pub(crate) struct AutoPlayLayout {
    pub main: Rect4,
    pub main_img: String,
    pub tab_img: String,
    pub tabs: [Rect4; 4],
    pub page: Rect4,
    pub start_rect: Rect4,
    pub start_img: String,
    pub stop_img: String,
    pub hide_rect: Rect4,
    pub hide_img: String,
}

impl AutoPlayLayout {
    pub fn load(files: &Files) -> Self {
        let ini = Ini::load(files, "UiAutoPlay");
        let rect_or = |sec: &str, def: Rect4| {
            ini.find(sec)
                .map(|s| s.rect())
                .filter(|r| r.w > 0.0 && r.h > 0.0)
                .unwrap_or(def)
        };
        let str_or = |sec: &str, def: &str| {
            ini.find(sec)
                .and_then(|s| s.str("Image"))
                .unwrap_or(def)
                .to_string()
        };
        let main = rect_or("Main", Rect4 { x: 244.0, y: 64.0, w: 320.0, h: 444.0 });
        let main_img = str_or("Main", r"\Spr\Ui\UiAutoPlay\bg.spr");
        let tab_img = str_or("RecoveryBtn", r"\Spr\Ui\UiAutoPlay\tab.spr");
        let tabs = [
            rect_or("RecoveryBtn", Rect4 { x: 9.0, y: 39.0, w: 72.0, h: 24.0 }),
            rect_or("PickBtn", Rect4 { x: 83.0, y: 39.0, w: 72.0, h: 24.0 }),
            rect_or("FightBtn", Rect4 { x: 157.0, y: 39.0, w: 72.0, h: 24.0 }),
            rect_or("OtherBtn", Rect4 { x: 231.0, y: 39.0, w: 72.0, h: 24.0 }),
        ];
        let page = rect_or("Page", Rect4 { x: 8.0, y: 68.0, w: 296.0, h: 358.0 });
        let start_rect = rect_or("UnActiveText", Rect4 { x: 12.0, y: 432.0, w: 130.0, h: 26.0 });
        let start_img = str_or("UnActiveText", r"\Spr\Ui\UiAutoPlay\btn_start.spr");
        let stop_img = str_or("ActiveText", r"\Spr\Ui\UiAutoPlay\btn_stop.spr");
        let hide_rect = rect_or("CloseText", Rect4 { x: 170.0, y: 432.0, w: 130.0, h: 26.0 });
        let hide_img = str_or("CloseText", r"\Spr\Ui\UiAutoPlay\btn_hide.spr");
        Self {
            main,
            main_img,
            tab_img,
            tabs,
            page,
            start_rect,
            start_img,
            stop_img,
            hide_rect,
            hide_img,
        }
    }
}

#[derive(Default)]
pub(crate) struct AutoUiArt {
    pub layout: Option<AutoPlayLayout>,
    pub bg: Option<Handle<Image>>,
    pub tab_frames: Vec<Handle<Image>>,
    pub start: Option<Handle<Image>>,
    pub stop: Option<Handle<Image>>,
    pub hide: Option<Handle<Image>>,
}

impl AutoUiArt {
    pub fn ensure_loaded(&mut self, files: &Files, images: &mut Assets<Image>) {
        if self.layout.is_none() {
            let al = AutoPlayLayout::load(files);
            self.bg = load_spr_frame(files, images, &al.main_img, 0);
            self.tab_frames = load_spr_frames(files, images, &al.tab_img);
            self.start = load_spr_frame(files, images, &al.start_img, 0);
            self.stop = load_spr_frame(files, images, &al.stop_img, 0);
            self.hide = load_spr_frame(files, images, &al.hide_img, 0);
            self.layout = Some(al);
        }
    }
}

/// Convert [`AutoPlayTab`] into a `ui_kit::TabBarState` index.
pub fn tab_bar_state(active: AutoPlayTab) -> TabBarState {
    let mut bar = TabBarState::new(AutoPlayTab::ALL.len());
    let idx = AutoPlayTab::ALL
        .iter()
        .position(|(t, _, _)| *t == active)
        .unwrap_or(0);
    bar.select(idx);
    bar
}

/// Scroll the Auto-Play settings page using `ui_kit::wheel_line_delta`.
pub fn scroll_auto_page(
    pointer: Res<UiPointerState>,
    mut wheel: MessageReader<MouseWheel>,
    mut q: Query<&mut ScrollPosition, With<AutoPageScroll>>,
) {
    if !pointer.allows(UiSurfaceKind::AutoSettingsPanel) {
        wheel.clear();
        return;
    }
    let dy = wheel_line_delta(&mut wheel) * AUTO_SCROLL_STEP_PX;
    if dy.abs() > f32::EPSILON {
        for mut sp in &mut q {
            sp.y = (sp.y - dy).max(0.0);
        }
    }
}

fn on_off(b: bool) -> String {
    if b {
        "Bật".to_string()
    } else {
        "Tắt".to_string()
    }
}

fn section_header(parent: &mut ChildSpawnerCommands, title: &str, top_gap: f32) {
    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            margin: UiRect::top(Val::Px(top_gap)),
            align_items: AlignItems::Center,
            column_gap: Val::Px(6.0),
            ..default()
        })
        .with_children(|h| {
            h.spawn(BitmapText::label(title, 11.5, Color::srgb_u8(245, 226, 148)));
            h.spawn((
                Node {
                    flex_grow: 1.0,
                    height: Val::Px(1.0),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.76, 0.58, 0.28, 0.42)),
            ));
        });
}

fn row_item(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    btn_lbl: String,
    act: P0Btn,
    active: bool,
) {
    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|r| {
            r.spawn(BitmapText::label(label, 12.0, Color::srgb_u8(232, 230, 214)));
            spawn_btn(r, btn_lbl, act, if active { BTN_ACTIVE } else { BTN_BG }, TEXT_MAIN, 11.5);
        });
}

fn compact_row(parent: &mut ChildSpawnerCommands, items: Vec<(&str, String, P0Btn, bool)>) {
    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            column_gap: Val::Px(6.0),
            ..default()
        })
        .with_children(|r| {
            for (lbl, val, act, active) in items {
                r.spawn(Node {
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(4.0),
                    ..default()
                })
                .with_children(|cell| {
                    cell.spawn(BitmapText::label(lbl, 11.0, Color::srgb_u8(232, 230, 214)));
                    spawn_btn(
                        cell,
                        val,
                        act,
                        if active { BTN_ACTIVE } else { BTN_BG },
                        TEXT_MAIN,
                        10.5,
                    );
                });
            }
        });
}

/// Spawn the Auto-Play settings panel using `UiAutoPlay.ini` coordinates and `ui_kit` window/tab metadata.
pub(crate) fn spawn_auto_panel(
    commands: &mut Commands,
    p0: &P0State,
    catalog: &SkillCatalog,
    layout: &UiLayoutMetrics,
    art: &AutoUiArt,
) {
    let a = p0.auto.clone();
    let active_tab = p0.auto_tab;
    let tab_bar = tab_bar_state(active_tab);
    let al = art.layout.as_ref().expect("auto_layout loaded");
    let has_bg = art.bg.is_some();

    let mut root = commands.spawn((
        P0PanelRoot,
        AutoSettingsPanelRoot,
        UiWindow::new("auto_settings", UiSurfaceKind::AutoSettingsPanel, UiLayer::DOCK_LEFT)
            .initially_open(true),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(layout.left_dock_top),
            left: Val::Px(layout.left_dock_left),
            width: Val::Px(al.main.w),
            height: Val::Px(al.main.h),
            border: if has_bg { UiRect::ZERO } else { UiRect::all(Val::Px(1.5)) },
            border_radius: if has_bg { BorderRadius::ZERO } else { BorderRadius::all(Val::Px(6.0)) },
            ..default()
        },
        GlobalZIndex(UiLayer::DOCK_LEFT),
        UiSurface::new(UiSurfaceKind::AutoSettingsPanel, UiLayer::DOCK_LEFT),
    ));
    if let Some(bg) = art.bg.clone() {
        root.insert(ImageNode::new(bg));
    } else {
        root.insert((BackgroundColor(PANEL_BG), BorderColor::all(PANEL_BORDER)));
    }

    root.with_children(|col| {
        // Title centered in top bar
        col.spawn(Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            top: Val::Px(10.0),
            width: Val::Px(al.main.w),
            height: Val::Px(18.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|h| {
            h.spawn(BitmapText {
                align: Align::Center,
                ..BitmapText::label("Tự Động Luyện Công [Z]", 13.0, TEXT_GOLD)
            });
        });

        // 4 tabs at exact UiAutoPlay.ini coordinates
        for (idx, ((tab, _, label), rect)) in AutoPlayTab::ALL.into_iter().zip(al.tabs).enumerate()
        {
            let is_active = tab_bar.active == idx;
            let frame = if is_active { 1 } else { 0 };
            let tab_img = art
                .tab_frames
                .get(frame)
                .or_else(|| art.tab_frames.first())
                .cloned();
            let fg = if is_active {
                Color::srgb_u8(255, 248, 178)
            } else {
                Color::srgb_u8(218, 224, 186)
            };
            let mut b = col.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(rect.x),
                    top: Val::Px(rect.y),
                    width: Val::Px(rect.w),
                    height: Val::Px(rect.h),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                P0Btn::AutoTab(tab),
            ));
            if let Some(img) = tab_img {
                b.insert(ImageNode::new(img));
            } else {
                b.insert(BackgroundColor(if is_active { BTN_GOLD } else { BTN_BG }));
            }
            b.with_children(|c| {
                c.spawn(BitmapText {
                    align: Align::Center,
                    ..BitmapText::label(label, 12.0, fg)
                });
            });
        }

        // Subtle horizontal hairline divider under the 4 tabs
        col.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(al.page.x + 8.0),
                top: Val::Px(al.page.y - 2.0),
                width: Val::Px((al.page.w - 16.0).max(0.0)),
                height: Val::Px(1.0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.76, 0.58, 0.28, 0.55)),
        ));

        // Page container at exact [Page] rect (scrollable with mouse wheel)
        col.spawn((
            AutoPageScroll,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(al.page.x),
                top: Val::Px(al.page.y),
                width: Val::Px(al.page.w),
                height: Val::Px(al.page.h),
                padding: UiRect::axes(Val::Px(10.0), Val::Px(8.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(7.0),
                overflow: Overflow::scroll_y(),
                ..default()
            },
            ScrollPosition::default(),
        ))
        .with_children(|page| {
            match active_tab {
                AutoPlayTab::Recovery => {
                    section_header(page, "Tự dùng dược phẩm (% / ms)", 0.0);
                    compact_row(
                        page,
                        vec![
                            ("Bơm SL", on_off(a.config.life_enabled), P0Btn::AutoToggleLife, a.config.life_enabled),
                            ("%", format!("{}%", a.config.hp_pct), P0Btn::AutoCycleHpPct, a.config.life_enabled),
                            ("ms", format!("{}", a.config.life_cd_ms), P0Btn::AutoCycleLifeCd, a.config.life_enabled),
                        ],
                    );
                    compact_row(
                        page,
                        vec![
                            ("Bơm NL", on_off(a.config.mana_enabled), P0Btn::AutoToggleMana, a.config.mana_enabled),
                            ("%", format!("{}%", a.config.mp_pct), P0Btn::AutoCycleMpPct, a.config.mana_enabled),
                            ("ms", format!("{}", a.config.mana_cd_ms), P0Btn::AutoCycleManaCd, a.config.mana_enabled),
                        ],
                    );
                    compact_row(
                        page,
                        vec![
                            ("3 ô", on_off(a.config.combo_life_enabled), P0Btn::AutoToggleComboLife, a.config.combo_life_enabled),
                            ("Dừng", format!("{}%", a.config.combo_life_stop_pct), P0Btn::AutoCycleComboStop, a.config.combo_life_enabled),
                            ("Gap", format!("{}ms", a.config.combo_life_gap_ms), P0Btn::AutoCycleComboGap, a.config.combo_life_enabled),
                        ],
                    );

                    section_header(page, "Tự dùng Thổ Địa Phù", 6.0);
                    compact_row(
                        page,
                        vec![
                            ("S/L <", if a.config.tp_life_less { format!("{}", a.config.tp_life_val) } else { "Tắt".into() }, P0Btn::AutoToggleTpLife, a.config.tp_life_less),
                            ("N/L <", if a.config.tp_mana_less { format!("{}", a.config.tp_mana_val) } else { "Tắt".into() }, P0Btn::AutoToggleTpMana, a.config.tp_mana_less),
                        ],
                    );
                    compact_row(
                        page,
                        vec![
                            ("Hết bình SL", on_off(a.config.tp_no_blood), P0Btn::AutoToggleTpNoBlood, a.config.tp_no_blood),
                            ("Hết bình NL", on_off(a.config.tp_no_mana), P0Btn::AutoToggleTpNoMana, a.config.tp_no_mana),
                        ],
                    );
                    compact_row(
                        page,
                        vec![
                            ("Tiền>(v)", if a.config.tp_high_money { format!("{}v", a.config.tp_high_money_van) } else { "Tắt".into() }, P0Btn::AutoToggleTpHighMoney, a.config.tp_high_money),
                            ("Đồ hư<", if a.config.tp_damage_equip { format!("{}", a.config.tp_damage_dur) } else { "Tắt".into() }, P0Btn::AutoToggleTpDamageEquip, a.config.tp_damage_equip),
                        ],
                    );
                    compact_row(
                        page,
                        vec![
                            ("Hết chỗ túi", on_off(a.config.tp_bag_full), P0Btn::AutoToggleTpBagFull, a.config.tp_bag_full),
                            ("Nguy<18%", on_off(a.config.auto_portal), P0Btn::AutoTogglePortal, a.config.auto_portal),
                        ],
                    );

                    section_header(page, "Tự động thực hiện", 6.0);
                    compact_row(
                        page,
                        vec![
                            ("Giải độc", on_off(a.config.anti_poison), P0Btn::AutoToggleAntiPoison, a.config.anti_poison),
                            ("Trở lại", on_off(a.config.return_from_portal), P0Btn::AutoToggleReturnPortal, a.config.return_from_portal),
                            ("Chờ", format!("{}s", a.config.return_from_portal_secs), P0Btn::AutoCycleReturnPortalSecs, a.config.return_from_portal),
                        ],
                    );
                }
                AutoPlayTab::Pick => {
                    const FILTER_ATTRS: &[(u16, &str)] = &[
                        (85, "Sinh lực"),
                        (89, "Nội lực"),
                        (97, "Sức mạnh"),
                        (98, "Thân pháp"),
                        (99, "Sinh khí"),
                        (100, "Nội công"),
                        (101, "Kháng độc"),
                        (102, "Kháng hỏa"),
                        (103, "Kháng lôi"),
                        (104, "Phòng thủ"),
                        (105, "Kháng băng"),
                        (111, "Tốc chạy"),
                        (115, "Tốc đánh"),
                    ];
                    let (_, cur_attr_lbl) = FILTER_ATTRS[a.filter_attr_idx % FILTER_ATTRS.len()];

                    section_header(page, "Tự động nhặt đồ", 0.0);
                    compact_row(
                        page,
                        vec![
                            ("Nhặt", a.config.pickup.label().into(), P0Btn::AutoCyclePickup, a.config.pickup != PickupFilter::Off),
                            ("Loại", a.config.pick_kind.label().into(), P0Btn::AutoCyclePickKind, a.config.pick_equip),
                        ],
                    );
                    compact_row(
                        page,
                        vec![
                            ("Trong thành", on_off(a.config.pick_fight_none), P0Btn::AutoTogglePickFightNone, a.config.pick_fight_none),
                            ("Ngân lượng", on_off(a.config.pick_money), P0Btn::AutoTogglePickMoney, a.config.pick_money),
                        ],
                    );
                    compact_row(
                        page,
                        vec![
                            ("Dược/đạo cụ", on_off(a.config.pick_not_equip), P0Btn::AutoTogglePickNotEquip, a.config.pick_not_equip),
                            ("Chạy nhặt", on_off(a.config.follow_pick), P0Btn::AutoToggleFollowPick, a.config.follow_pick),
                        ],
                    );
                    compact_row(
                        page,
                        vec![
                            ("Trang bị", on_off(a.config.pick_equip), P0Btn::AutoTogglePickEquip, a.config.pick_equip),
                            ("Giữ TS", on_off(a.config.save_jewelry), P0Btn::AutoToggleSaveJewelry, a.config.save_jewelry),
                        ],
                    );

                    section_header(page, "Lọc thuộc tính trang bị", 6.0);
                    compact_row(
                        page,
                        vec![
                            ("Lọc TT", on_off(a.config.filter_equip_enabled), P0Btn::AutoToggleFilterEquip, a.config.filter_equip_enabled),
                            (cur_attr_lbl, format!(">={}", a.filter_min_val), P0Btn::AutoCycleFilterMin, a.config.filter_equip_enabled),
                        ],
                    );
                    compact_row(
                        page,
                        vec![
                            ("Thuộc tính", cur_attr_lbl.into(), P0Btn::AutoCycleFilterAttr, true),
                            ("Thêm", "+".into(), P0Btn::AutoFilterAdd, true),
                            ("Xóa", "-".into(), P0Btn::AutoFilterDel, !a.config.filter_magic.is_empty()),
                            ("Hết", "×".into(), P0Btn::AutoFilterDelAll, !a.config.filter_magic.is_empty()),
                        ],
                    );
                    let rules_text = if a.config.filter_magic.is_empty() {
                        "(Chưa có bộ lọc - luôn nhặt Hoàng Kim)".to_string()
                    } else {
                        a.config
                            .filter_magic
                            .iter()
                            .map(|r| {
                                let name = FILTER_ATTRS
                                    .iter()
                                    .find(|(id, _)| *id == r.attrib_id)
                                    .map(|(_, n)| *n)
                                    .unwrap_or("TT");
                                format!("{name}>={}", r.min_value)
                            })
                            .collect::<Vec<_>>()
                            .join(", ")
                    };
                    page.spawn(
                        BitmapText::label(rules_text, 10.5, Color::srgb_u8(218, 255, 165))
                            .wrapped(al.page.w - 24.0),
                    );
                }
                AutoPlayTab::Fight => {
                    let skill_lbl = |sid: u16| -> String {
                        if sid == 0 {
                            "Trống".to_string()
                        } else if let Some(m) = catalog.0.get(&sid) {
                            m.name.clone()
                        } else {
                            format!("#{sid}")
                        }
                    };

                    section_header(page, "Tự động luyện công", 0.0);
                    compact_row(
                        page,
                        vec![
                            ("Đánh quái", on_off(a.config.kill_npc), P0Btn::AutoToggleKillNpc, a.config.kill_npc),
                            ("Tiếp cận", if a.config.fight_near { format!("{}px", a.config.fight_near_dist as i32) } else { "Tắt".into() }, P0Btn::AutoToggleFightNear, a.config.fight_near),
                        ],
                    );
                    compact_row(
                        page,
                        vec![
                            ("Đuổi theo", on_off(a.config.follow_target), P0Btn::AutoToggleFollowTarget, a.config.follow_target),
                            ("Phạm vi", format!("{}px", a.config.radius as i32), P0Btn::AutoCycleRadius, true),
                        ],
                    );
                    compact_row(
                        page,
                        vec![
                            ("Bỏ bận", on_off(a.config.over_target), P0Btn::AutoToggleOverTarget, a.config.over_target),
                            ("Quanh điểm", on_off(a.config.anchor_radius_enabled), P0Btn::AutoToggleAnchorRadius, a.config.anchor_radius_enabled),
                        ],
                    );
                    compact_row(
                        page,
                        vec![
                            ("Giữ KC", if a.config.keep_distance > 0.0 { format!("{}px", a.config.keep_distance as i32) } else { "Tắt".into() }, P0Btn::AutoCycleKeepDistance, a.config.keep_distance > 0.0),
                            ("Tự Buff", on_off(a.config.auto_buff), P0Btn::AutoToggleBuff, a.config.auto_buff),
                        ],
                    );
                    compact_row(
                        page,
                        vec![
                            ("Gần", format!("{}px", a.config.fight_near_dist as i32), P0Btn::AutoCycleFightNearDist, a.config.fight_near),
                            ("Auto", if a.state.enabled { "CHẠY".into() } else { "Tắt".into() }, P0Btn::ToggleAuto, a.state.enabled),
                        ],
                    );
                    compact_row(
                        page,
                        vec![
                            ("Chế độ", a.config.buff_mode.label().into(), P0Btn::AutoCycleBuffMode, a.config.buff_mode == jx_auto::BuffMode::BuffOnly),
                            ("Mở đầu", skill_lbl(a.config.opener_skill), P0Btn::AutoCycleOpenerSkill, a.config.opener_skill != 0),
                            ("Boss", skill_lbl(a.config.boss_skill), P0Btn::AutoCycleBossSkill, a.config.boss_skill != 0),
                        ],
                    );
                    for i in 0..5 {
                        let sid = a.config.combat_skills[i];
                        row_item(
                            page,
                            &format!("Chiêu {}:", i + 1),
                            skill_lbl(sid),
                            P0Btn::AutoCycleCombatSkill(i as u8),
                            sid != 0,
                        );
                    }
                    section_header(page, "Hỗ trợ 1-3 & Hào quang 1-3 (giây)", 6.0);
                    for i in 0..3 {
                        compact_row(
                            page,
                            vec![
                                ("HT", skill_lbl(a.config.support_skills[i]), P0Btn::AutoCycleSupportSkill(i as u8), a.config.support_skills[i] != 0),
                                ("Lặp", format!("{}s", a.config.support_repeat_ms[i] / 1000), P0Btn::AutoCycleSupportRepeat(i as u8), a.config.support_skills[i] != 0),
                            ],
                        );
                    }
                    for i in 0..3 {
                        compact_row(
                            page,
                            vec![
                                ("HQ", skill_lbl(a.config.aura_skills[i]), P0Btn::AutoCycleAuraSkill(i as u8), a.config.aura_skills[i] != 0),
                                ("Lặp", format!("{}s", a.config.aura_repeat_ms[i] / 1000), P0Btn::AutoCycleAuraRepeat(i as u8), a.config.aura_skills[i] != 0),
                            ],
                        );
                    }
                    compact_row(
                        page,
                        vec![
                            ("Hồi máu ĐĐ", if a.config.life_rep_enabled { format!("<{}%", a.config.life_rep_pct) } else { "Tắt".into() }, P0Btn::AutoToggleLifeRep, a.config.life_rep_enabled),
                            ("%", format!("{}%", a.config.life_rep_pct), P0Btn::AutoCycleLifeRepPct, a.config.life_rep_enabled),
                            ("Skill", if a.config.life_rep_skill == 0 { "Auto".into() } else { format!("#{}", a.config.life_rep_skill) }, P0Btn::AutoCycleLifeRepSkill, a.config.life_rep_enabled),
                        ],
                    );
                }
                AutoPlayTab::Other => {
                    section_header(page, "Hành trang & Rương", 0.0);
                    row_item(page, "Tự quay về tâm bãi:", on_off(a.config.return_to_anchor), P0Btn::AutoToggleReturn, a.config.return_to_anchor);
                    row_item(page, "Cất đồ vào rương:", on_off(a.config.stash_items), P0Btn::AutoToggleStashItems, a.config.stash_items);
                    row_item(page, "Cất bạc (giữ 5 vạn):", on_off(a.config.stash_money), P0Btn::AutoToggleStashMoney, a.config.stash_money);
                    row_item(page, "Rút bạc (tối thiểu 2 vạn):", on_off(a.config.withdraw_money), P0Btn::AutoToggleWithdrawMoney, a.config.withdraw_money);
                    row_item(page, "Xếp hành trang định kỳ:", if a.config.sort_bag { format!("{}s", a.config.sort_bag_interval_secs) } else { "Tắt".into() }, P0Btn::AutoToggleSortBag, a.config.sort_bag);
                    section_header(page, "Theo sau & Di chuyển", 6.0);
                    row_item(page, "Theo sau:", if a.config.follow_enabled { format!("{}px", a.config.follow_radius as i32) } else { "Tắt".into() }, P0Btn::AutoToggleFollow, a.config.follow_enabled);
                    row_item(page, "Phạm vi theo sau:", format!("{}px", a.config.follow_radius as i32), P0Btn::AutoCycleFollowRadius, a.config.follow_enabled);
                    row_item(page, "Đi theo tọa độ:", if a.config.move_waypoints_enabled { format!("{} điểm", a.config.move_waypoints.len()) } else { "Tắt".into() }, P0Btn::AutoToggleMoveWaypoints, a.config.move_waypoints_enabled);
                    page.spawn(Node {
                        width: Val::Percent(100.0),
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(8.0),
                        ..default()
                    })
                    .with_children(|r| {
                        spawn_btn(r, "Thêm tọa độ", P0Btn::AutoWaypointAdd, BTN_ACTIVE, TEXT_MAIN, 11.0);
                        spawn_btn(r, "Xóa hết", P0Btn::AutoWaypointDelAll, BTN_DANGER, TEXT_MAIN, 11.0);
                    });
                    section_header(page, "Tổ đội & Ngựa", 6.0);
                    row_item(page, "Tổ đội tự động:", if a.config.party_enabled { a.config.party_kind.label().into() } else { "Tắt".into() }, P0Btn::AutoToggleParty, a.config.party_enabled);
                    row_item(page, "Chế độ tổ đội:", a.config.party_kind.label().into(), P0Btn::AutoCyclePartyKind, a.config.party_enabled);
                    row_item(page, "Tự lên/xuống ngựa:", on_off(a.config.auto_horse), P0Btn::AutoToggleAutoHorse, a.config.auto_horse);
                    section_header(page, "Sửa đồ / Bán rác / Mua thuốc", 6.0);
                    row_item(page, "Sửa đồ khi về thành:", on_off(a.config.auto_repair), P0Btn::AutoToggleRepair, a.config.auto_repair);
                    row_item(page, "Bán rác (trừ đồ quý):", on_off(a.config.sell_trash), P0Btn::AutoToggleSellTrash, a.config.sell_trash);
                    row_item(page, "Giữ trang bị giá >:", if a.config.save_trash_price > 0 { format!("{}l", a.config.save_trash_price) } else { "Tắt".into() }, P0Btn::AutoCycleSaveTrashPrice, a.config.save_trash_price > 0);
                    row_item(page, "Mua máu (SL):", if a.config.buy_hp_enabled { format!("Giữ {}", a.config.buy_hp_target) } else { "Tắt".into() }, P0Btn::AutoToggleBuyHp, a.config.buy_hp_enabled);
                    row_item(page, "Số lượng máu giữ:", format!("{}", a.config.buy_hp_target), P0Btn::AutoCycleBuyHpTarget, a.config.buy_hp_enabled);
                    row_item(page, "Mua nội lực (NL):", if a.config.buy_mp_enabled { format!("Giữ {}", a.config.buy_mp_target) } else { "Tắt".into() }, P0Btn::AutoToggleBuyMp, a.config.buy_mp_enabled);
                    row_item(page, "Số lượng NL giữ:", format!("{}", a.config.buy_mp_target), P0Btn::AutoCycleBuyMpTarget, a.config.buy_mp_enabled);

                    section_header(page, "Lưu / Xuất / Nhập cấu hình", 6.0);
                    let preset_display = if a.preset_editing {
                        format!("{}|", a.preset_name)
                    } else if a.preset_name.is_empty() {
                        "(nhập tên)".to_string()
                    } else {
                        a.preset_name.clone()
                    };
                    row_item(
                        page,
                        "Tên file cấu hình:",
                        preset_display,
                        P0Btn::AutoFocusPresetInput,
                        a.preset_editing,
                    );
                    page.spawn(Node {
                        width: Val::Percent(100.0),
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(8.0),
                        ..default()
                    })
                    .with_children(|r| {
                        spawn_btn(r, "Xuất cấu hình", P0Btn::AutoExportConfig, BTN_GOLD, TEXT_MAIN, 11.5);
                        spawn_btn(r, "Nhập cấu hình", P0Btn::AutoImportConfig, BTN_ACTIVE, TEXT_MAIN, 11.5);
                    });
                    page.spawn(Node {
                        width: Val::Percent(100.0),
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|r| {
                        r.spawn(BitmapText::label("Khôi phục mặc định:", 12.0, Color::srgb_u8(232, 230, 214)));
                        spawn_btn(r, "Reset auto", P0Btn::AutoResetConfig, BTN_DANGER, TEXT_MAIN, 11.5);
                    });
                    if !a.last_notice.is_empty() {
                        page.spawn(
                            BitmapText::label(a.last_notice.clone(), 11.0, TEXT_GOLD)
                                .wrapped(al.page.w - 24.0),
                        );
                    }
                }
            }

            page.spawn(
                BitmapText::label(
                    "Mẹo: Gán chiêu đánh vào ô Phải hoặc F2-F8, bật [Z] ngoài thành để Auto tự đánh, tự buff, tự bơm thuốc.",
                    11.0,
                    TEXT_MUTED,
                )
                .wrapped(al.page.w - 24.0),
            );
        });

        // Bottom Start/Stop button at exact [ActiveText]/[UnActiveText] rect
        let toggle_img = if a.state.enabled {
            art.stop.clone()
        } else {
            art.start.clone()
        };
        let mut start_btn = col.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(al.start_rect.x),
                top: Val::Px(al.start_rect.y),
                width: Val::Px(al.start_rect.w),
                height: Val::Px(al.start_rect.h),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            P0Btn::ToggleAuto,
        ));
        if let Some(img) = toggle_img {
            start_btn.insert(ImageNode::new(img));
        } else {
            start_btn.insert(BackgroundColor(if a.state.enabled { BTN_DANGER } else { BTN_ACTIVE }));
            start_btn.with_children(|c| {
                c.spawn(BitmapText::label(
                    if a.state.enabled { "Dừng Auto" } else { "Bắt đầu" },
                    12.0,
                    TEXT_MAIN,
                ));
            });
        }

        // Bottom Hide button at exact [CloseText] rect
        let mut hide_btn = col.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(al.hide_rect.x),
                top: Val::Px(al.hide_rect.y),
                width: Val::Px(al.hide_rect.w),
                height: Val::Px(al.hide_rect.h),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            P0Btn::CloseModals,
        ));
        if let Some(img) = art.hide.clone() {
            hide_btn.insert(ImageNode::new(img));
        } else {
            hide_btn.insert(BackgroundColor(BTN_BG));
            hide_btn.with_children(|c| {
                c.spawn(BitmapText::label("Ẩn", 12.0, TEXT_MAIN));
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_is_bare_at_distinguishes_frame_and_interactive_zones() {
        assert!(!auto_is_bare_at(Vec2::new(-1.0, 10.0)));
        assert!(!auto_is_bare_at(Vec2::new(AUTO_PANEL_SIZE.x, 10.0)));
        // Title bar is bare/draggable
        assert!(auto_is_bare_at(Vec2::new(100.0, 12.0)));
        // Tab bar, page content, and bottom buttons are interactive
        assert!(!auto_is_bare_at(Vec2::new(20.0, 48.0)));
        assert!(!auto_is_bare_at(Vec2::new(50.0, 120.0)));
        assert!(!auto_is_bare_at(Vec2::new(50.0, 440.0)));
    }

    #[test]
    fn tab_bar_state_tracks_active_auto_tab() {
        assert_eq!(tab_bar_state(AutoPlayTab::Recovery).active, 0);
        assert_eq!(tab_bar_state(AutoPlayTab::Pick).active, 1);
        assert_eq!(tab_bar_state(AutoPlayTab::Fight).active, 2);
        assert_eq!(tab_bar_state(AutoPlayTab::Other).active, 3);
    }
}
