//! Shared SHXT (`<= 9x`) faction Auto-Play presets reusing `jx_auto::AutoConfig`.

use jx_auto::AutoConfig;

use crate::config::ArchetypeConfig;

/// Auto preset combining shared `jx_auto::AutoConfig` with faction skill priority (SHXT <= 9x).
#[derive(Clone, Debug, PartialEq)]
pub struct FactionAutoPreset {
    pub auto: AutoConfig,
    pub primary_skills: Vec<u16>,
    pub buff_skills: Vec<u16>,
    pub aura_skills: Vec<u16>,
    pub preferred_range: f32,
}

impl Default for FactionAutoPreset {
    fn default() -> Self {
        Self {
            auto: AutoConfig::default(),
            primary_skills: vec![53, 1, 2],
            buff_skills: Vec::new(),
            aura_skills: Vec::new(),
            preferred_range: 120.0,
        }
    }
}

/// Default SHXT (`<= 9x`) preset per sect. No 120/150+ skills.
pub fn default_preset_for_faction(faction: &str) -> FactionAutoPreset {
    match faction.trim().to_ascii_lowercase().as_str() {
        "emei" | "nga my" | "峨嵋派" => FactionAutoPreset {
            auto: AutoConfig {
                radius: 750.0,
                hp_pct: 70,
                mp_pct: 45,
                auto_buff: true,
                ..AutoConfig::default()
            },
            primary_skills: vec![328, 380, 80, 85],
            buff_skills: vec![92, 86, 109],
            aura_skills: vec![101, 102],
            preferred_range: 280.0,
        },
        "tianwang" | "thien vuong" | "天王帮" => FactionAutoPreset {
            auto: AutoConfig {
                radius: 700.0,
                hp_pct: 65,
                mp_pct: 30,
                auto_buff: true,
                ..AutoConfig::default()
            },
            primary_skills: vec![323, 325, 322, 29, 30],
            buff_skills: vec![36],
            aura_skills: Vec::new(),
            preferred_range: 96.0,
        },
        "shaolin" | "thieu lam" | "少林派" => FactionAutoPreset {
            auto: AutoConfig { hp_pct: 65, mp_pct: 30, ..AutoConfig::default() },
            primary_skills: vec![318, 319, 321, 10],
            buff_skills: vec![21],
            aura_skills: vec![273],
            preferred_range: 120.0,
        },
        "wudang" | "vo dang" | "武当派" => FactionAutoPreset {
            auto: AutoConfig { hp_pct: 65, mp_pct: 50, ..AutoConfig::default() },
            primary_skills: vec![365, 368, 155, 165],
            buff_skills: vec![157, 160],
            aura_skills: Vec::new(),
            preferred_range: 300.0,
        },
        "tangmen" | "duong mon" | "唐门" => FactionAutoPreset {
            auto: AutoConfig { hp_pct: 60, mp_pct: 40, ..AutoConfig::default() },
            primary_skills: vec![339, 302, 342, 48],
            buff_skills: vec![45],
            aura_skills: Vec::new(),
            preferred_range: 320.0,
        },
        "wudu" | "ngu doc" | "五毒教" => FactionAutoPreset {
            auto: AutoConfig { hp_pct: 65, mp_pct: 45, ..AutoConfig::default() },
            primary_skills: vec![353, 355, 65, 70],
            buff_skills: vec![64, 67],
            aura_skills: vec![75],
            preferred_range: 260.0,
        },
        "cuiyan" | "thuy yen" | "翠烟门" => FactionAutoPreset {
            auto: AutoConfig { hp_pct: 65, mp_pct: 45, ..AutoConfig::default() },
            primary_skills: vec![336, 337, 113, 111],
            buff_skills: vec![106, 109],
            aura_skills: Vec::new(),
            preferred_range: 280.0,
        },
        "gaibang" | "cai bang" | "丐帮" => FactionAutoPreset {
            auto: AutoConfig { hp_pct: 65, mp_pct: 40, ..AutoConfig::default() },
            primary_skills: vec![357, 359, 128, 122],
            buff_skills: vec![130],
            aura_skills: Vec::new(),
            preferred_range: 260.0,
        },
        "tianren" | "thien nhan" | "天忍教" => FactionAutoPreset {
            auto: AutoConfig { hp_pct: 65, mp_pct: 40, ..AutoConfig::default() },
            primary_skills: vec![361, 362, 142, 138],
            buff_skills: vec![148],
            aura_skills: Vec::new(),
            preferred_range: 240.0,
        },
        "kunlun" | "con lon" | "昆仑派" => FactionAutoPreset {
            auto: AutoConfig { hp_pct: 65, mp_pct: 45, ..AutoConfig::default() },
            primary_skills: vec![372, 375, 172, 175],
            buff_skills: vec![178, 174],
            aura_skills: vec![182],
            preferred_range: 290.0,
        },
        _ => FactionAutoPreset::default(),
    }
}

/// Resolve an archetype's effective preset, applying `config.json` overrides on top of faction defaults.
pub fn resolve_archetype_preset(arch: &ArchetypeConfig) -> FactionAutoPreset {
    let mut preset = default_preset_for_faction(&arch.faction);
    if let Some(auto) = &arch.auto {
        preset.auto = auto.clone();
    }
    if !arch.skill_priority.is_empty() {
        preset.primary_skills = arch.skill_priority.clone();
    }
    if !arch.buff_skills.is_empty() {
        preset.buff_skills = arch.buff_skills.clone();
    }
    if !arch.aura_skills.is_empty() {
        preset.aura_skills = arch.aura_skills.clone();
    }
    preset
}

/// Select the next skill to cast for a bot following the shared Auto preset:
/// 1. Activate preferred aura if none is active.
/// 2. Cast preferred buff when `auto_buff && buff_ready`.
/// 3. Cast highest-priority available primary skill.
pub fn select_next_skill(
    preset: &FactionAutoPreset,
    available_skills: &[u16],
    active_aura: Option<u16>,
    buff_ready: bool,
) -> Option<u16> {
    if active_aura.is_none() {
        if let Some(&aura) = preset.aura_skills.iter().find(|id| available_skills.contains(id)) {
            return Some(aura);
        }
    }
    if preset.auto.auto_buff && buff_ready {
        if let Some(&buff) = preset.buff_skills.iter().find(|id| available_skills.contains(id)) {
            return Some(buff);
        }
    }
    preset
        .primary_skills
        .iter()
        .copied()
        .find(|id| available_skills.contains(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinct_factions_choose_distinct_auto_skills() {
        let emei = default_preset_for_faction("emei");
        let tw = default_preset_for_faction("tianwang");

        assert_ne!(emei.primary_skills, tw.primary_skills);
        assert_ne!(emei.auto.hp_pct, tw.auto.hp_pct);

        // Emei activates aura first, then buff, then primary
        let emei_skills = [328, 92, 101];
        assert_eq!(select_next_skill(&emei, &emei_skills, None, true), Some(101));
        assert_eq!(select_next_skill(&emei, &emei_skills, Some(101), true), Some(92));
        assert_eq!(select_next_skill(&emei, &emei_skills, Some(101), false), Some(328));

        // Tianwang casts buff when ready, then melee primary
        let tw_skills = [323, 36];
        assert_eq!(select_next_skill(&tw, &tw_skills, None, true), Some(36));
        assert_eq!(select_next_skill(&tw, &tw_skills, None, false), Some(323));
    }

    #[test]
    fn config_json_overrides_faction_preset() {
        let raw = r#"{
            "id": "tw_custom",
            "faction": "tianwang",
            "skill_priority": [325, 323],
            "buff_skills": [36],
            "auto": { "hp_pct": 80, "mp_pct": 25, "auto_buff": false, "radius": 600.0 }
        }"#;
        let arch: ArchetypeConfig = serde_json::from_str(raw).unwrap();
        let resolved = resolve_archetype_preset(&arch);
        assert_eq!(resolved.auto.hp_pct, 80);
        assert!(!resolved.auto.auto_buff);
        assert_eq!(resolved.primary_skills, vec![325, 323]);
        // Buff skipped when auto_buff overridden to false
        assert_eq!(select_next_skill(&resolved, &[325, 36], None, true), Some(325));
    }
}
