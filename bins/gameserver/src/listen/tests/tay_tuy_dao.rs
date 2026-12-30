//! Kiểm chứng dữ liệu Tẩy Tủy đảo (242-318), NPC/cọc tập đánh, 12 trap và bản vá SHXT (#843).

use super::*;
use std::collections::HashSet;
use std::path::Path;

const CLEARSKILL_SCRIPTS: [&str; 7] = [
    r"\script\missions\clearskill\head.lua",
    r"\script\missions\clearskill\clearhole.lua",
    r"\script\missions\clearskill\testhole.lua",
    r"\script\missions\clearskill\mission.lua",
    r"\script\missions\clearskill\timer.lua",
    r"\script\missions\clearskill\camperman.lua",
    r"\script\missions\clearskill\playerdeath.lua",
];

const NPC_THICH_MINH: &str =
    r"\script\global\dac_thu_dung_dia\mong_canh\npc\lo_nhan_ban_tang.lua";
const NPC_DUOC_PHIEN: &str =
    r"\script\global\dac_thu_dung_dia\mong_canh\npc\lo_nhan_duoc_phien.lua";

const ISLAND_TRAPS: [&str; 8] = [
    r"\script\global\dac_thu_dung_dia\mong_canh\trap\chien_dau_thiet_hoan_diem_1.lua",
    r"\script\global\dac_thu_dung_dia\mong_canh\trap\chien_dau_thiet_hoan_diem_2.lua",
    r"\script\global\dac_thu_dung_dia\mong_canh\trap\chien_dau_thiet_hoan_diem_3.lua",
    r"\script\global\dac_thu_dung_dia\mong_canh\trap\chien_dau_thiet_hoan_diem_4.lua",
    r"\script\global\dac_thu_dung_dia\mong_canh\trap\mong_canh_to_mong_canh_son_dong_1.lua",
    r"\script\global\dac_thu_dung_dia\mong_canh\trap\mong_canh_to_mong_canh_son_dong_2.lua",
    r"\script\global\dac_thu_dung_dia\mong_canh\trap\mong_canh_to_mong_canh_son_dong_3.lua",
    r"\script\global\dac_thu_dung_dia\mong_canh\trap\mong_canh_to_mong_canh_son_dong_4.lua",
];

const CAVE_TRAPS: [&str; 4] = [
    r"\script\global\dac_thu_dung_dia\mong_canh_son_dong\trap\mong_canh_son_dong_to_mong_canh_1.lua",
    r"\script\global\dac_thu_dung_dia\mong_canh_son_dong\trap\mong_canh_son_dong_to_mong_canh_2.lua",
    r"\script\global\dac_thu_dung_dia\mong_canh_son_dong\trap\mong_canh_son_dong_to_mong_canh_3.lua",
    r"\script\global\dac_thu_dung_dia\mong_canh_son_dong\trap\mong_canh_son_dong_to_mong_canh_4.lua",
];

fn trap_id_of(vpath: &str) -> u32 {
    let gbk = jx_data::encode_gbk(&jx_data::ten_file::to_original(vpath));
    jx_pak::file_name_to_id(&gbk)
}

fn find_tab_script(text: &str, target_id: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let mut cols = line.split('\t');
        let id = cols.next()?.trim().trim_start_matches('\u{feff}');
        let script = cols.next()?.trim();
        (id == target_id).then(|| script.to_ascii_lowercase())
    })
}

#[test]
#[cfg_attr(no_server_data, ignore = "cần data/server")]
fn tay_tuy_dao_maps_242_318_configs_npcs_dummies_and_traps_load_cleanly_843() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/server");
    let (root, start, ..) = crate::open_data(data.to_str().unwrap(), None).expect("data/server");

    // 1. WorldSet.ini + MapList.ini có đủ 77 map 242..=318.
    let all_ids: Vec<i32> = (242..=318).collect();
    let (all_slots, _) = crate::find_maps(&root, Some(&all_ids));
    assert_eq!(all_slots.len(), 77, "thiếu map 242..=318 trong WorldSet.ini/MapList.ini");
    let slot_ids: HashSet<i32> = all_slots.iter().map(|s| s.id).collect();
    for wid in 242..=318 {
        assert!(slot_ids.contains(&wid), "thiếu map {wid} trong WorldSet.ini");
    }

    // 2. RevivePos.ini có điểm hồi sinh [242]..[248] -> 1 = (51680, 102400).
    let (rev_pos, _) = load_revive_positions(&root);
    for wid in 242..=248 {
        assert_eq!(
            rev_pos.get(&(wid, 1)),
            Some(&(51680, 102400)),
            "RevivePos.ini thiếu/lệch [{wid}] mục 1"
        );
    }

    // 3. missions.txt (ID 10) và timertask.txt (ID 20) khớp clearskill.
    let missions_txt = root
        .read_text(r"\settings\task\missions.txt")
        .expect("missions.txt");
    assert_eq!(
        find_tab_script(&missions_txt, "10").as_deref(),
        Some(r"\script\missions\clearskill\mission.lua"),
        "missions.txt thiếu/lệch Mission ID 10"
    );

    let timer_txt = root
        .read_text(r"\settings\timertask.txt")
        .expect("timertask.txt");
    assert_eq!(
        find_tab_script(&timer_txt, "20").as_deref(),
        Some(r"\script\missions\clearskill\timer.lua"),
        "timertask.txt thiếu/lệch Timer ID 20"
    );

    // 4. Nạp 7 map đảo (242..=248) + 8 map sơn động đại diện cho đủ 7 thành (249..318).
    let sample_maps = [242, 243, 244, 245, 246, 247, 248, 249, 259, 269, 279, 289, 299, 309, 318];
    let (slots, tables) = crate::find_maps(&root, Some(&sample_maps));
    assert_eq!(slots.len(), sample_maps.len());
    let maps = crate::load_maps(&root, &slots);
    assert_eq!(maps.len(), sample_maps.len());
    let world = build_world(
        root,
        &maps,
        None,
        start,
        Modules::of_pack(&[]).unwrap(),
        tables,
        None,
        None,
    );

    // Kiểm tra tên map và tọa độ hồi sinh không bị chặn vật cản trên 7 đảo.
    for wid in 242..=248 {
        assert_eq!(world.map_names.label(wid), "Tẩy Tủy Đảo", "tên map {wid}");
        let (reg, cell) = jx_data::locate(51680, 102400);
        let grid = world
            .obstacles
            .get(&(wid, reg.0, reg.1))
            .unwrap_or_else(|| panic!("map {wid} thiếu vùng hồi sinh {reg:?}"));
        assert!(
            !jx_data::is_blocked(grid, cell),
            "map {wid} điểm hồi sinh (51680, 102400) bị chặn"
        );
    }
    for wid in [249, 259, 269, 279, 289, 299, 309, 318] {
        let label = world.map_names.label(wid);
        assert!(
            label.contains("Tẩy Tủy đảo sơn động"),
            "map {wid} tên không phải tiếng Việt: {label}"
        );
    }

    // 5. Kiểm tra NPC Thích Minh, Dược sư và 3 loại cọc tập đánh (3000 / 10000 / 30000 máu) trên đảo 242.
    let npcs = world.npcs.lock().unwrap();
    let island_npcs: Vec<_> = npcs.iter().filter(|n| n.world == 242).collect();
    assert!(!island_npcs.is_empty(), "map 242 không có NPC nào");

    let has_thich_minh = island_npcs.iter().any(|n| {
        n.script
            .to_ascii_lowercase()
            .ends_with(r"lo_nhan_ban_tang.lua")
    });
    assert!(has_thich_minh, "map 242 thiếu NPC lo_nhan_ban_tang.lua (Thích Minh)");

    let has_duoc_phien = island_npcs.iter().any(|n| {
        n.script
            .to_ascii_lowercase()
            .ends_with(r"lo_nhan_duoc_phien.lua")
    });
    assert!(has_duoc_phien, "map 242 thiếu NPC lo_nhan_duoc_phien.lua");

    let dummies: HashSet<(i32, i32)> = island_npcs
        .iter()
        .filter(|n| n.kind == 0)
        .map(|n| (n.template, n.hp_max))
        .collect();
    for (tpl, expected_hp, label) in [
        (585, 3000, "Cọc gỗ"),
        (587, 10000, "Bao cát"),
        (586, 30000, "Mộc nhân"),
    ] {
        assert!(
            dummies.contains(&(tpl, expected_hp)),
            "map 242 thiếu {label} (template={tpl}, hp_max={expected_hp}); thấy: {dummies:?}"
        );
    }

    // 6. Kiểm tra đủ 12 trap khớp bảng băm ten_file.tsv và gắn thực tế vào map 242 / 249.
    let island_trap_ids: HashSet<u32> = maps
        .iter()
        .find(|m| m.id == 242)
        .unwrap()
        .traps
        .values()
        .copied()
        .collect();
    for vpath in ISLAND_TRAPS {
        let tid = trap_id_of(vpath);
        assert!(
            world.trap_scripts.contains_key(&tid),
            "world.trap_scripts thiếu trap đảo {vpath} (0x{tid:08x})"
        );
        assert!(
            island_trap_ids.contains(&tid),
            "Region_S map 242 thiếu trap {vpath} (0x{tid:08x})"
        );
    }

    let cave_trap_ids: HashSet<u32> = maps
        .iter()
        .find(|m| m.id == 249)
        .unwrap()
        .traps
        .values()
        .copied()
        .collect();
    for vpath in CAVE_TRAPS {
        let tid = trap_id_of(vpath);
        assert!(
            world.trap_scripts.contains_key(&tid),
            "world.trap_scripts thiếu trap động {vpath} (0x{tid:08x})"
        );
        assert!(
            cave_trap_ids.contains(&tid),
            "Region_S map 249 thiếu trap {vpath} (0x{tid:08x})"
        );
    }
}

#[test]
#[cfg_attr(no_server_data, ignore = "cần data/server")]
fn tay_tuy_dao_scripts_are_shxt_clean_and_compile_in_lua_vm_843() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/server");
    let root = DataRoot::open(&data).expect("data/server");

    // 1. Kiểm tra bản vá SHXT trong lo_nhan_ban_tang.lua, clearhole.lua và head.lua.
    let ban_tang = root.read_text(NPC_THICH_MINH).expect("lo_nhan_ban_tang.lua");
    assert!(
        !ban_tang.contains("OnCanCel"),
        "lo_nhan_ban_tang.lua vẫn còn lỗi gõ nhầm OnCanCel"
    );
    assert!(
        ban_tang.contains("function OnCancel()"),
        "lo_nhan_ban_tang.lua thiếu hàm OnCancel()"
    );

    let clearhole = root
        .read_text(r"\script\missions\clearskill\clearhole.lua")
        .expect("clearhole.lua");
    for forbidden in [
        "CSP_JEnterClearMap_Skill2",
        "CSP_JEnterClearMap_Prop2",
        "CSP_JEnterClearMap_All2",
        "2390",
        "2391",
        "Bạch Ngọc",
        "Tử Ngọc",
    ] {
        assert!(
            !clearhole.contains(forbidden),
            "clearhole.lua vẫn còn phần hậu SHXT: {forbidden}"
        );
    }

    // 2. Biên dịch và nạp toàn bộ 21 script Tẩy Tủy đảo qua Lua VM để đảm bảo không lỗi cú pháp/Include.
    let tables = PlayerTables::load(&root);
    let worlds = HashMap::new();
    let mut player = crate::lua_vm::ScriptPlayerView {
        name: "TayTuyCheck".into(),
        team: Default::default(),
        world: 242,
        x: 51680,
        y: 102400,
        stats: CharacterStats::new_wood(&tables),
    };

    let all_scripts = CLEARSKILL_SCRIPTS
        .iter()
        .chain([NPC_THICH_MINH, NPC_DUOC_PHIEN].iter())
        .chain(ISLAND_TRAPS.iter())
        .chain(CAVE_TRAPS.iter());
    for script in all_scripts {
        let res = crate::lua_vm::run_script(&root, &tables, &worlds, script, "__nonexistent_syntax_check__", &mut player);
        assert!(
            res.is_ok(),
            "script {script} lỗi nạp/biên dịch Lua: {:?}",
            res.err()
        );
    }
}

const STATION_SCRIPT: &str = r"\script\global\station.lua";
const CLEARHOLE_SCRIPT: &str = r"\script\missions\clearskill\clearhole.lua";
const HEART_HEAD_SCRIPT: &str = r"\script\item\heart_head.lua";

const SEVEN_CITIES: [(i32, i32, i32); 7] = [
    (1, 242, 1),   // Phượng Tường -> đảo 242
    (11, 243, 2),  // Thành Đô -> đảo 243
    (162, 244, 3), // Đại Lý -> đảo 244
    (37, 245, 4),  // Biện Kinh -> đảo 245
    (78, 246, 5),  // Tương Dương -> đảo 246
    (80, 247, 6),  // Dương Châu -> đảo 247
    (176, 248, 7), // Lâm An -> đảo 248
];

fn add_quest_jewels(
    catalog: &ItemCatalog,
    stats: &mut CharacterStats,
    detail: u16,
    count: usize,
    uid_seq: &mut u32,
) {
    for _ in 0..count {
        *uid_seq += 1;
        let item = catalog
            .make_lua_item(crate::item::ITEM_GENRE_QUEST, detail, 0, 1, 0, *uid_seq)
            .unwrap_or_else(|| panic!("thiếu quest item detail={detail}"));
        stats.add_to_bag(item).expect("còn ô trống hành trang");
    }
}

fn make_city_player(tables: &PlayerTables, world: i32, level: i32, camp: i32) -> crate::lua_vm::ScriptPlayerView {
    let mut stats = CharacterStats::new_wood(tables);
    stats.level = level;
    stats.camp = camp;
    stats.cur_camp = camp;
    stats.faction = if camp == 0 { String::new() } else { "少林派".into() };
    stats.rev_pos = (world, 1);
    crate::lua_vm::ScriptPlayerView {
        name: "TayTuyHero".into(),
        team: crate::lua_vm::ScriptTeamView {
            id: 1,
            is_leader: true,
            members: vec![1, 2],
        },
        world,
        x: 51200,
        y: 102400,
        stats,
    }
}

#[test]
#[cfg_attr(no_server_data, ignore = "cần data/server")]
fn tay_tuy_dao_seven_cities_gates_free_and_jewel_entries_844() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/server");
    let root = DataRoot::open(&data).expect("data/server");
    let tables = PlayerTables::load(&root);
    let catalog = ItemCatalog::load(&root);

    let mut worlds: HashMap<i32, (i32, i32)> = HashMap::new();
    for (city, island, _) in SEVEN_CITIES {
        worlds.insert(city, (51200, 102400));
        worlds.insert(island, (51680, 102400));
    }

    // 1. Chặn cấp < 50 và bạch danh (camp == 0).
    let mut low_lv = make_city_player(&tables, 1, 49, 1);
    let out = crate::lua_vm::run_script(&root, &tables, &worlds, STATION_SCRIPT, "GotoClearSkillMap", &mut low_lv).unwrap();
    assert!(out.warped.is_none());
    assert!(matches!(out.dialog, Some(crate::lua_vm::LuaDialog::Talk { ref pages, .. }) if pages.iter().any(|p| p.contains("50"))));

    let mut white = make_city_player(&tables, 1, 60, 0);
    let out = crate::lua_vm::run_script(&root, &tables, &worlds, STATION_SCRIPT, "GotoClearSkillMap", &mut white).unwrap();
    assert!(out.warped.is_none());
    assert!(matches!(out.dialog, Some(crate::lua_vm::LuaDialog::Talk { ref pages, .. }) if pages.iter().any(|p| p.contains("kỹ năng"))));

    // 2. Vào miễn phí từ đủ 7 thành qua station.lua -> CSP_FreeEnterClearMap, rồi rời đảo về đúng thành.
    for (city, island, _) in SEVEN_CITIES {
        let mut p = make_city_player(&tables, city, 60, 1);
        p.stats.rev_pos = (city, 3);
        let out = crate::lua_vm::run_script(&root, &tables, &worlds, STATION_SCRIPT, "GotoClearSkillMap", &mut p).unwrap();
        assert!(
            matches!(out.dialog, Some(crate::lua_vm::LuaDialog::Select { ref options, .. }) if options.iter().any(|(_, cb)| cb == "CSP_FreeEnterClearMap")),
            "thành {city} phải mở menu miễn phí"
        );

        let enter_out = crate::lua_vm::run_script(&root, &tables, &worlds, STATION_SCRIPT, "CSP_FreeEnterClearMap", &mut p).unwrap();
        assert!(enter_out.leave_team, "thành {city} phải rời đội khi vào đảo");
        assert_eq!(enter_out.warped, Some((island, 1615 * 32, 3200 * 32)), "thành {city} vào sai đảo");
        assert_eq!(p.stats.tasks.get(&145).copied(), Some(3), "lần miễn phí phải là chế độ toàn phần (3)");
        assert_eq!(p.stats.tasks.get(&204).copied(), Some(city), "lưu rev_pos world cũ");
        assert_eq!(p.stats.tasks.get(&205).copied(), Some(3), "lưu rev_pos id cũ");
        assert_eq!(p.stats.rev_pos, (island, 1), "đặt rev_pos tạm trên đảo");
        assert!(!p.stats.death_punish, "SetPunish(0) trên đảo");
        assert!(p.stats.disabled_use_town_p, "DisabledUseTownP(1)");
        assert!(p.stats.disabled_use_heart, "DisabledUseHeart(1)");
        assert!(p.stats.disabled_stall, "DisabledStall(1)");
        assert_eq!(p.stats.fight_state, 0, "SetFightState(0)");

        // Rời đảo qua Thích Minh (lo_nhan_ban_tang.lua -> LeaveHere_yes); giả lập đang có tổ đội trên đảo.
        p.world = island;
        p.x = 1615 * 32;
        p.y = 3200 * 32;
        p.team = crate::lua_vm::ScriptTeamView {
            id: 2,
            is_leader: true,
            members: vec![1, 2],
        };
        let leave_out = crate::lua_vm::run_script(&root, &tables, &worlds, NPC_THICH_MINH, "LeaveHere_yes", &mut p).unwrap();
        assert!(leave_out.leave_team);
        let (back_city, _, _) = leave_out.warped.expect("phải dịch chuyển về thành gốc");
        assert_eq!(back_city, city, "đảo {island} phải đưa về đúng thành {city}");
        assert_eq!(p.stats.rev_pos, (city, 3), "khôi phục rev_pos gốc từ task 204/205");
        assert!(!p.stats.disabled_use_town_p);
        assert!(!p.stats.disabled_use_heart);
        assert!(!p.stats.disabled_stall);
        assert!(p.stats.death_punish, "SetPunish(1) khi rời đảo");
        assert!(!p.stats.logout_rv, "SetLogoutRV(0) khi rời đảo");
        assert_eq!(p.stats.tasks.get(&144).copied(), Some(1), "tăng bộ đếm miễn phí task 144");
        assert_eq!(p.stats.tasks.get(&150).copied().unwrap_or(0), 0);
    }

    // 3. Các lần sau (task 144 == 1): kiểm tra menu CreateTaskSay và 3 chế độ bảo thạch (thiếu / dư / đủ).
    let mut uid = 1000u32;

    // 3a. Chỉ kỹ năng: < 3 Thủy Tinh bị chặn, > 3 bị chặn, đúng 3 (238 + 239 + 240) vào thành công.
    let mut p_skill = make_city_player(&tables, 78, 80, 1);
    p_skill.stats.tasks.insert(144, 1);
    let menu = crate::lua_vm::run_script(&root, &tables, &worlds, STATION_SCRIPT, "GotoClearSkillMap", &mut p_skill).unwrap();
    let callbacks: Vec<String> = match menu.dialog {
        Some(crate::lua_vm::LuaDialog::Select { options, .. }) => options.into_iter().map(|(_, cb)| cb).collect(),
        other => panic!("CreateTaskSay phải tạo Select menu, nhận: {other:?}"),
    };
    assert!(callbacks.contains(&"CSP_JEnterClearMap_Skill".to_string()));
    assert!(callbacks.contains(&"CSP_JEnterClearMap_Prop".to_string()));
    assert!(callbacks.contains(&"CSP_JEnterClearMap_All".to_string()));
    assert!(!callbacks.iter().any(|c| c.ends_with('2')), "không còn nhánh hậu SHXT Bạch/Tử Ngọc");

    add_quest_jewels(&catalog, &mut p_skill.stats, 238, 2, &mut uid);
    let fail_low = crate::lua_vm::run_script(&root, &tables, &worlds, CLEARHOLE_SCRIPT, "CSP_JEnterClearMap_Skill", &mut p_skill).unwrap();
    assert!(fail_low.warped.is_none(), "mang 2 Thủy Tinh phải bị chặn");
    assert_eq!(p_skill.stats.quest_item_count(238), 2);

    add_quest_jewels(&catalog, &mut p_skill.stats, 239, 1, &mut uid);
    add_quest_jewels(&catalog, &mut p_skill.stats, 240, 1, &mut uid); // tổng 4 viên -> dư
    let fail_high = crate::lua_vm::run_script(&root, &tables, &worlds, CLEARHOLE_SCRIPT, "CSP_JEnterClearMap_Skill", &mut p_skill).unwrap();
    assert!(fail_high.warped.is_none(), "mang 4 Thủy Tinh phải bị chặn do dư");

    // Gỡ 1 viên 238 để còn đúng 3 viên hỗn hợp (238 + 239 + 240).
    let pos_238 = p_skill.stats.bag.iter().position(|i| i.genre == 4 && i.detail == 238).unwrap();
    p_skill.stats.bag.remove(pos_238);
    let ok_skill = crate::lua_vm::run_script(&root, &tables, &worlds, CLEARHOLE_SCRIPT, "CSP_JEnterClearMap_Skill", &mut p_skill).unwrap();
    assert_eq!(ok_skill.warped, Some((246, 1615 * 32, 3200 * 32)));
    assert_eq!(p_skill.stats.tasks.get(&145).copied(), Some(1));
    assert_eq!(p_skill.stats.quest_item_count(238), 0);
    assert_eq!(p_skill.stats.quest_item_count(239), 0);
    assert_eq!(p_skill.stats.quest_item_count(240), 0);

    // Rời đảo -> tăng task 150 (không tăng task 144).
    p_skill.world = 246;
    let leave_j = crate::lua_vm::run_script(&root, &tables, &worlds, NPC_THICH_MINH, "LeaveHere_yes", &mut p_skill).unwrap();
    assert_eq!(leave_j.warped.map(|w| w.0), Some(78));
    assert_eq!(p_skill.stats.tasks.get(&144).copied(), Some(1));
    assert_eq!(p_skill.stats.tasks.get(&150).copied(), Some(1));

    // 3b. Chỉ tiềm năng: 5 viên Tinh Hồng Bảo Thạch (353) bị chặn; 6 viên vào thành công (task 145 = 2).
    let mut p_prop = make_city_player(&tables, 37, 80, 1);
    p_prop.stats.tasks.insert(144, 1);
    p_prop.stats.task_temps.insert(101, 4); // Biện Kinh -> đảo 245
    add_quest_jewels(&catalog, &mut p_prop.stats, 353, 5, &mut uid);
    let fail_prop = crate::lua_vm::run_script(&root, &tables, &worlds, CLEARHOLE_SCRIPT, "CSP_JEnterClearMap_Prop", &mut p_prop).unwrap();
    assert!(fail_prop.warped.is_none());
    assert_eq!(p_prop.stats.quest_item_count(353), 5);

    add_quest_jewels(&catalog, &mut p_prop.stats, 353, 1, &mut uid);
    let ok_prop = crate::lua_vm::run_script(&root, &tables, &worlds, CLEARHOLE_SCRIPT, "CSP_JEnterClearMap_Prop", &mut p_prop).unwrap();
    assert_eq!(ok_prop.warped, Some((245, 1615 * 32, 3200 * 32)));
    assert_eq!(p_prop.stats.tasks.get(&145).copied(), Some(2));
    assert_eq!(p_prop.stats.quest_item_count(353), 0);

    // 3c. Cả hai: cần đúng 3 Thủy Tinh + 6 Tinh Hồng Bảo Thạch -> task 145 = 3.
    let mut p_all = make_city_player(&tables, 176, 80, 1);
    p_all.stats.tasks.insert(144, 1);
    p_all.stats.task_temps.insert(101, 7); // Lâm An -> đảo 248
    add_quest_jewels(&catalog, &mut p_all.stats, 353, 6, &mut uid);
    add_quest_jewels(&catalog, &mut p_all.stats, 238, 2, &mut uid);
    let fail_all = crate::lua_vm::run_script(&root, &tables, &worlds, CLEARHOLE_SCRIPT, "CSP_JEnterClearMap_All", &mut p_all).unwrap();
    assert!(fail_all.warped.is_none(), "thiếu Thủy Tinh không được trừ 353");
    assert_eq!(p_all.stats.quest_item_count(353), 6);

    add_quest_jewels(&catalog, &mut p_all.stats, 240, 1, &mut uid);
    let ok_all = crate::lua_vm::run_script(&root, &tables, &worlds, CLEARHOLE_SCRIPT, "CSP_JEnterClearMap_All", &mut p_all).unwrap();
    assert_eq!(ok_all.warped, Some((248, 1615 * 32, 3200 * 32)));
    assert_eq!(p_all.stats.tasks.get(&145).copied(), Some(3));
    assert_eq!(p_all.stats.quest_item_count(353), 0);
    assert_eq!(p_all.stats.quest_item_count(238), 0);
    assert_eq!(p_all.stats.quest_item_count(240), 0);
}

#[test]
#[cfg_attr(no_server_data, ignore = "cần data/server")]
fn tay_tuy_dao_blocks_portal_heart_stall_and_persists_state_across_relog_844() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/server");
    let (root, start, ..) = crate::open_data(data.to_str().unwrap(), None).expect("data/server");
    let (slots, tables) = crate::find_maps(&root, Some(&[1, 242]));
    let maps = crate::load_maps(&root, &slots);
    let world = build_world(
        root,
        &maps,
        None,
        start,
        Modules::of_pack(&[]).unwrap(),
        tables,
        None,
        None,
    );

    // Tạo nhân vật ở Phượng Tường (1) và cho vào Tẩy Tủy đảo (242) qua Lua.
    let mut role = Role::from_role_data(
        &jx_role::starter_role_data("ttd_acct", "TayTuyUser", 0, 0, 1),
        &world.player_tables,
        &world.item_catalog,
        &world.obstacles,
        (1, 51200, 102400),
    );
    role.stats.level = 65;
    role.stats.camp = 1;
    role.stats.cur_camp = 1;
    role.stats.faction = "少林派".into();
    role.stats.rev_pos = (1, 1);
    // Thêm Thổ Địa Phù + Thần Hành Phù vào hành trang.
    let tp = world
        .item_catalog
        .make_lua_item(crate::item::ITEM_GENRE_TOWNPORTAL, 0, 0, 1, 0, 9001)
        .expect("town portal");
    let sxf = world
        .item_catalog
        .make_lua_item(crate::item::ITEM_GENRE_MAGIC, 1, 1266, 1, 0, 9002)
        .expect("shenxingfu");
    role.stats.add_to_bag(tp).unwrap();
    role.stats.add_to_bag(sxf).unwrap();

    let mut pv = crate::lua_vm::ScriptPlayerView {
        name: role.name.clone(),
        team: Default::default(),
        world: 1,
        x: 51200,
        y: 102400,
        stats: role.stats.clone(),
    };
    pv.stats.task_temps.insert(101, 1);
    {
        let root_guard = world.root.lock().unwrap();
        let out = crate::lua_vm::run_script(
            &root_guard,
            &world.player_tables,
            &world.loaded_worlds,
            CLEARHOLE_SCRIPT,
            "CSP_FreeEnterClearMap",
            &mut pv,
        )
        .unwrap();
        assert_eq!(out.warped, Some((242, 1615 * 32, 3200 * 32)));
    }
    role.world = 242;
    role.x = 1615 * 32;
    role.y = 3200 * 32;
    role.stats = pv.stats;
    role.stats.fight_state = 1; // giả lập đang đứng ngoài vùng chiến đấu để thử Thổ Địa Phù
    role.stats.logout_rv = true; // như sau khi qua trap CSP_SwitchTrap

    // 1. Lưu ra RoleData -> JSON -> nạp lại (giả lập thoát game giữa chừng trên đảo).
    let saved = role.to_role_data("ttd_acct");
    assert!(saved.disabled_use_town_p);
    assert!(saved.disabled_use_heart);
    assert!(saved.disabled_stall);
    assert!(saved.logout_rv);
    let json = serde_json::to_string(&saved).unwrap();
    let reloaded_data: jx_role::RoleData = serde_json::from_str(&json).unwrap();
    let rev_spawn = world.resolve_revive_pos(
        reloaded_data.rev_pos.0,
        reloaded_data.rev_pos.1,
        reloaded_data.world,
    );
    assert_eq!(rev_spawn, (242, 51680, 102400));

    let mut restored = Role::from_role_data(
        &reloaded_data,
        &world.player_tables,
        &world.item_catalog,
        &world.obstacles,
        rev_spawn,
    );
    world.map_rules.apply(restored.world, &mut restored.stats);

    // Sau đăng nhập lại: logout_rv đưa về điểm hồi sinh đảo (242, 51680, 102400) phi chiến đấu,
    // đồng thời giữ nguyên cờ disabled_use_town_p / disabled_use_heart / disabled_stall.
    assert_eq!((restored.world, restored.x, restored.y), (242, 51680, 102400));
    assert_eq!(restored.stats.fight_state, 0);
    assert!(!restored.stats.logout_rv);
    assert!(restored.stats.disabled_use_town_p);
    assert!(restored.stats.disabled_use_heart);
    assert!(restored.stats.disabled_stall);
    assert_eq!(restored.stats.tasks.get(&204).copied(), Some(1));
    assert_eq!(restored.stats.tasks.get(&205).copied(), Some(1));
    assert_eq!(restored.stats.tasks.get(&144).copied().unwrap_or(0), 0);

    // 2. Sau khi relog, nói chuyện với Thích Minh phải hợp lệ (CSP_CheckValid() == 1, không báo bất hợp pháp).
    {
        let root_guard = world.root.lock().unwrap();
        let mut view = crate::lua_vm::ScriptPlayerView {
            name: restored.name.clone(),
            team: Default::default(),
            world: restored.world,
            x: restored.x,
            y: restored.y,
            stats: restored.stats.clone(),
        };
        let dlg = crate::lua_vm::run_script(
            &root_guard,
            &world.player_tables,
            &world.loaded_worlds,
            NPC_THICH_MINH,
            "main",
            &mut view,
        )
        .unwrap();
        let crate::lua_vm::LuaDialog::Select { text: prompt, options } = dlg.dialog.expect("menu Thích Minh") else {
            panic!("phải mở menu Select hợp lệ sau relog");
        };
        assert!(!prompt.contains("không thể vào đảo Tẩy Tủy"), "bị coi là vào đảo bất hợp pháp: {prompt}");
        assert!(options.iter().any(|(_, cb)| cb == "DoClearSkill"));
        assert!(options.iter().any(|(_, cb)| cb == "DoClearProp"));

        // Kiểm tra Tâm Tâm Tương Ánh Phù bị chặn bởi IsDisabledUseHeart(PlayerIndex) == 1.
        let heart_out = crate::lua_vm::run_script(
            &root_guard,
            &world.player_tables,
            &world.loaded_worlds,
            HEART_HEAD_SCRIPT,
            "use_heart",
            &mut view,
        )
        .unwrap();
        assert!(
            heart_out.messages.iter().any(|m| m.contains("Tâm Tâm")),
            "Tâm Tâm Tương Ánh Phù phải bị chặn trên đảo: {:?}",
            heart_out.messages
        );
    }

    // 3. Kiểm tra lệnh server chặn Thổ Địa Phù và Thần Hành Phù sau relog.
    restored.stats.fight_state = 1;
    world.accounts.lock().unwrap().insert(
        "ttd_acct".into(),
        Account {
            password: String::new(),
            role: Some(restored),
            active_session: Some(1),
        },
    );
    let mut acct = Some("ttd_acct".to_string());
    let tp_resp = command("use_portal", &mut acct, 1, &world);
    assert!(
        tp_resp.contains("fail town_portal_disabled"),
        "Thổ Địa Phù phải bị chặn trên đảo sau relog: {tp_resp}"
    );
    let sxf_resp = crate::listen::commands::run_quest_tp(
        &world,
        "ttd_acct",
        |_, _| Some((1, 51200, 102400, "Phượng Tường".into())),
        |_| false,
    );
    assert!(
        sxf_resp.contains("fail forbidden_map"),
        "Thần Hành Phù phải bị chặn trên đảo sau relog: {sxf_resp}"
    );

    // 4. Kiểm tra đường đăng nhập lại khi Role còn cached trong RAM cũng áp dụng logout_rv.
    {
        let mut accounts = world.accounts.lock().unwrap();
        let r = accounts.get_mut("ttd_acct").unwrap().role.as_mut().unwrap();
        r.x = 1584 * 32;
        r.y = 3232 * 32;
        r.stats.fight_state = 1;
        r.stats.logout_rv = true;
    }
    let mut relog_acct = Some("ttd_acct".to_string());
    let enter_resp = command("enter TayTuyUser", &mut relog_acct, 2, &world);
    assert!(
        enter_resp.contains("ok TayTuyUser 242 51680 102400"),
        "cached re-enter với logout_rv phải đưa về điểm hồi sinh 242: {enter_resp}"
    );
    let accounts = world.accounts.lock().unwrap();
    let r = accounts.get("ttd_acct").unwrap().role.as_ref().unwrap();
    assert_eq!(r.stats.fight_state, 0);
    assert!(!r.stats.logout_rv);
    assert!(r.stats.disabled_use_town_p);
}
