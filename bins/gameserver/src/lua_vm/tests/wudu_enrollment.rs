use super::*;

const RECRUITER: &str = r"\script\global\各派接引弟子\五毒接引弟子.lua";
const MASTER: &str = r"\script\江南区\五毒教\总寨\npc\路人_教主黑面郎君.lua";

#[test]
#[cfg_attr(no_server_data, ignore = "cần data/server")]
fn wudu_649_enrollment_levels_and_world_task() {
    let root = server_data().expect("cần data/server");
    let tables = PlayerTables::load(&root);
    for level in [10, 60, 90] {
        for world_task in [240, 250] {
            let mut stats = CharacterStats::new_wood(&tables);
            stats.series = 1;
            stats.level = level;
            stats.tasks.insert(1000, world_task);
            let initial: Vec<u16> = stats.skills.iter().map(|s| s.id).collect();
            let mut p = ScriptPlayerView {
                name: "Ngũ Độc".into(),
                team: Default::default(),
                world: 53,
                x: 0,
                y: 0,
                stats,
            };
            let out = run_script(
                &root,
                &tables,
                &HashMap::new(),
                RECRUITER,
                "enroll_select",
                &mut p,
            )
            .unwrap();
            assert!(matches!(out.dialog, Some(LuaDialog::Select { .. })));
            run_script(&root, &tables, &HashMap::new(), RECRUITER, "go", &mut p).unwrap();
            assert_eq!(p.stats.tasks.get(&10), Some(&(10 * 256)));
            assert_eq!(p.stats.tasks.get(&1000), Some(&260));
            assert_eq!(p.stats.faction, "wudu");
            let mut added: Vec<_> = p
                .stats
                .skills
                .iter()
                .map(|s| s.id)
                .filter(|id| !initial.contains(id))
                .collect();
            added.sort();
            assert_eq!(added, [63, 65]);
        }
    }
}

#[test]
#[cfg_attr(no_server_data, ignore = "cần data/server")]
fn wudu_649_master_opens_legacy_dialog_without_later_hooks() {
    let root = server_data().expect("cần data/server");
    let tables = PlayerTables::load(&root);
    let mut stats = CharacterStats::new_wood(&tables);
    stats.series = 1;
    stats.level = 50;
    stats.faction = "wudu".into();
    stats.tasks.insert(10, 60 * 256);
    let mut p = ScriptPlayerView {
        name: "Ngũ Độc".into(),
        team: Default::default(),
        world: 189,
        x: 0,
        y: 0,
        stats,
    };
    let out = run_script(&root, &tables, &HashMap::new(), MASTER, "main", &mut p).unwrap();
    assert!(
        matches!(out.dialog, Some(LuaDialog::Select { options, .. }) if options.iter().any(|(_, cb)| cb == "L60_get_yes") && options.iter().all(|(_, cb)| !cb.contains("120") && !cb.contains("daiyitoushi")))
    );
    let text = root.read_text(MASTER).unwrap();
    for hook in [
        "tbVNG_LY2011",
        "vt06_",
        "lvl120skill",
        "daiyitoushi",
        "allbrother_0801",
    ] {
        assert!(!text.contains(hook), "{hook}");
    }
}

#[test]
#[cfg_attr(no_server_data, ignore = "cần data/server")]
fn wudu_649_manifest_maps_load() {
    let root = server_data().expect("cần data/server");
    let manifest: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../scripts/wudu_data_manifest.json"
    ))
    .unwrap();
    let worlds = crate::world::load_worlds(&root);
    let mut placed = Vec::new();
    for (id, folder) in manifest["maps"].as_object().unwrap() {
        let id: i32 = id.parse().unwrap();
        let slots: Vec<_> = worlds.iter().filter(|w| w.id == id).collect();
        assert_eq!(slots.len(), 1, "map {id}");
        assert_eq!(slots[0].folder.replace('\\', "/"), folder.as_str().unwrap());
        assert!(
            matches!(slots[0].state, crate::world::WorldState::Loaded { .. }),
            "map {id}"
        );
        let map = crate::region::load_map(&root, slots[0]).unwrap();
        assert!(!map.real_regions.is_empty(), "map {id}");
        placed.extend(map.npcs.into_iter().map(|npc| npc.script));
        placed.extend(map.objs.into_iter().map(|obj| obj.script));
    }
    for suffix in [
        "战斗_wul60_雁荡派1代弟子.lua",
        "战斗_wul60_雁荡派掌门.lua",
        "路人_教主黑面郎君.lua",
    ] {
        assert!(
            placed.iter().any(|script| script.ends_with(suffix)),
            "thiếu NPC/quái {suffix}"
        );
    }
}
