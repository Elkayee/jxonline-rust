//! View-other-player equipment window (`data/client/ui/ui3/khan_doi_phuong_ngoan_gia_trang_bi.ini`).
//!
//! Wire protocol from gameserver (`c2sViewEquip` `0x080f31d0`, `SendEquipItemInfo` `0x080c2560`):
//! - `equip_view_begin <player_id> <wire_name> <level> <series> <sex> <world_stat> <pk_display> <mate_wire_name>`
//! - `equip_view_item <slot> <item_protocol_fields...>`
//! - `equip_view_end`
//!
//! Snapshots are committed atomically on `equip_view_end`.

use bevy::prelude::*;

use crate::ui::{parse_ini, Rect4};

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
    Rect4 {
        x: s.keys.get("Left").and_then(|v| v.parse().ok()).unwrap_or(0.0),
        y: s.keys.get("Top").and_then(|v| v.parse().ok()).unwrap_or(0.0),
        w: s.keys.get("Width").and_then(|v| v.parse().ok()).unwrap_or(0.0),
        h: s.keys.get("Height").and_then(|v| v.parse().ok()).unwrap_or(0.0),
    }
}

impl ViewEquipLayout {
    pub fn parse(ini_text: &str) -> Self {
        let secs = parse_ini(ini_text);
        let find = |name: &str| secs.iter().find(|s| s.name == name);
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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ViewedEquipItem {
    pub slot: usize,
    pub raw_fields: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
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
    building: Option<ViewedPlayerEquip>,
}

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
        self.building = None;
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
                let raw_fields = parts.collect::<Vec<_>>().join(" ");
                if let Some(b) = self.building.as_mut() {
                    b.items.push(ViewedEquipItem { slot, raw_fields });
                }
                true
            }
            "equip_view_end" => {
                if let Some(done) = self.building.take() {
                    self.current = Some(done);
                    self.open = true;
                }
                true
            }
            _ => false,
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
    fn loads_shxt_view_equip_layout() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../data/client/ui/ui3/khan_doi_phuong_ngoan_gia_trang_bi.ini");
        let text = std::fs::read_to_string(path).expect("view equip ini");
        let layout = ViewEquipLayout::parse(&text);
        assert_eq!(layout.male_window.w, 205.0);
        assert_eq!(layout.male_window.h, 448.0);
        assert_eq!(layout.female_window.w, 205.0);
        for r in layout.slots {
            assert!(r.w > 0.0 && r.h > 0.0);
        }
        assert!(layout.close_rect.w > 0.0);
    }
}
