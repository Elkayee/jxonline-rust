use super::*;
use crate::listen::commands::tick_system_time_tasks;

#[test]
#[cfg_attr(any(no_server_data, no_client_data), ignore = "cần data/server và data/client")]
fn fengling_schedule_and_boarding_scenario() {
    let Some(mut sc) = ScenarioWorld::from_server_data(336) else {
        eprintln!("bỏ qua: không có dữ liệu map Phong Lăng Độ");
        return;
    };
    let mut report = ScenarioReport::new("Phong Lăng Độ: lịch mở thuyền, báo danh và API (#552)");

    // Load mission tables (`missions.txt`, `TimerTask.txt`, `systemtimetask.txt`) and register
    // boat worlds 337, 338, 339 so `SubWorldID2Idx` resolves all three boats.
    {
        let mut root = sc.world.root.lock().unwrap();
        let mgr = crate::mission::MissionManager::load(&mut root);
        *sc.world.missions.lock().unwrap() = mgr;
    }
    for wid in [337, 338, 339] {
        sc.world.loaded_worlds.insert(wid, (1646 * 32, 3233 * 32));
    }
    let boat_ids: Vec<i32> = [337, 338, 339]
        .iter()
        .copied()
        .filter(|id| sc.world.loaded_worlds.contains_key(id))
        .collect();
    report.record(
        "World 337/338/339 đã nạp trong loaded_worlds",
        "[337, 338, 339]",
        format!("{boat_ids:?}"),
        boat_ids == vec![337, 338, 339],
        String::new(),
    );

    let p1 = PlayerCfg {
        x: 1646 * 32,
        y: 3233 * 32,
        camp: 1,
        fight_state: 1,
        ..PlayerCfg::new("fld_p1", "KhachThuyen1")
    };
    let p2 = PlayerCfg {
        x: 1646 * 32 + 32,
        y: 3233 * 32,
        camp: 2,
        fight_state: 1,
        ..PlayerCfg::new("fld_p2", "KhachThuyen2")
    };
    sc.spawn_player(p1);
    sc.spawn_player(p2);

    // 1. Trigger systemtimetask.txt at 00:00:00 -> opens mission 15 on 337, 338, 339.
    tick_system_time_tasks(&sc.world, 100, 0);
    let (opened_all, states, timers_ok) = {
        let mgr = sc.world.missions.lock().unwrap();
        let all = [337, 338, 339]
            .iter()
            .all(|&wid| mgr.get(wid, 15).is_some());
        let st: Vec<i32> = [337, 338, 339]
            .iter()
            .map(|&wid| mgr.get(wid, 15).map(|m| m.get_value(1)).unwrap_or(-1))
            .collect();
        let t_ok = [337, 338, 339].iter().all(|&wid| {
            mgr.get(wid, 15).is_some_and(|m| {
                m.timers.iter().flatten().any(|t| t.timer_id == 28)
                    && m.timers.iter().flatten().any(|t| t.timer_id == 29)
            })
        });
        (all, st, t_ok)
    };
    report.record(
        "systemtimetask.txt (00:00) mở mission 15 trên 337/338/339, MS_STATE=1 và bật timer 28/29",
        "opened=true, states=[1, 1, 1], timers=true",
        format!("opened={opened_all}, states={states:?}, timers={timers_ok}"),
        opened_all && states == vec![1, 1, 1] && timers_ok,
        String::new(),
    );

    // 2. Duplicate tick within the same minute slot (00:00:30) does NOT re-trigger.
    let due_again = sc.world.missions.lock().unwrap().take_due_system_time_tasks(30);
    report.record(
        "Không kích hoạt trùng trong cùng phút 00:00",
        "due=[]",
        format!("due={due_again:?}"),
        due_again.is_empty(),
        String::new(),
    );

    // 3. Next hour (01:00:00) runs CloseMission(15); OpenMission(15); SetMissionV(1, 1)
    // and MUST leave MS_STATE = 1 (InitMission must not overwrite it back to 0).
    tick_system_time_tasks(&sc.world, 200, 3600);
    let states_reopen: Vec<i32> = {
        let mgr = sc.world.missions.lock().unwrap();
        [337, 338, 339]
            .iter()
            .map(|&wid| mgr.get(wid, 15).map(|m| m.get_value(1)).unwrap_or(-1))
            .collect()
    };
    report.record(
        "Mở lại chuyến mới (01:00) giữ MS_STATE=1 sau InitMission",
        "states=[1, 1, 1]",
        format!("states={states_reopen:?}"),
        states_reopen == vec![1, 1, 1],
        String::new(),
    );

    // 4. ForbidEnmity(1) blocks pk::open_revenge; ForbidEnmity(0) allows it again.
    let err_forbidden = {
        let mut accounts = sc.world.accounts.lock().unwrap();
        accounts.get_mut("fld_p1").unwrap().role.as_mut().unwrap().stats.forbid_enmity = true;
        crate::pk::open_revenge(&mut accounts, "fld_p1", "fld_p2", 200)
    };
    let ok_allowed = {
        let mut accounts = sc.world.accounts.lock().unwrap();
        accounts.get_mut("fld_p1").unwrap().role.as_mut().unwrap().stats.forbid_enmity = false;
        crate::pk::open_revenge(&mut accounts, "fld_p1", "fld_p2", 201)
    };
    report.record(
        "ForbidEnmity(1) chặn cừu sát, ForbidEnmity(0) mở lại",
        "err=true, ok=true",
        format!("err={}, ok={}", err_forbidden.is_err(), ok_allowed.is_ok()),
        err_forbidden.is_err() && ok_allowed.is_ok(),
        String::new(),
    );

    // 5. ClearMapNpc / ClearMapTrap / ClearMapObj via Lua VM on 337 only.
    let d1 = sc.spawn_dummy(DummyCfg::new(9001, 1600 * 32, 3200 * 32, 1000));
    let d2 = sc.spawn_dummy(DummyCfg::new(9002, 1600 * 32, 3200 * 32, 1000));
    {
        let mut npcs = sc.world.npcs.lock().unwrap();
        if let Some(n) = npcs.iter_mut().find(|n| n.id == d1) {
            n.world = 337;
        }
        if let Some(n) = npcs.iter_mut().find(|n| n.id == d2) {
            n.world = 338;
        }
        drop(npcs);
        let mut ground = sc.world.ground_items.lock().unwrap();
        ground.push(GroundItem {
            id: 9901,
            world: 337,
            x: 1600 * 32,
            y: 3200 * 32,
            kind: GroundKind::Money(100),
            owner: None,
            belong_until: 0,
            spawned_tick: 200,
            life_ticks: 1000,
        });
        ground.push(GroundItem {
            id: 9902,
            world: 338,
            x: 1600 * 32,
            y: 3200 * 32,
            kind: GroundKind::Money(100),
            owner: None,
            belong_until: 0,
            spawned_tick: 200,
            life_ticks: 1000,
        });
    }
    let tmp_rel = "script/__verify_clear_552.lua";
    let tmp_path = sc.world.root.lock().unwrap().root().join(tmp_rel);
    std::fs::write(
        &tmp_path,
        "function main()\n  ClearMapNpc(337)\n  ClearMapTrap(337)\n  ClearMapObj(337)\nend\n",
    )
    .unwrap();
    let clear_res = {
        let mut pv = crate::lua_vm::ScriptPlayerView {
            name: "test".into(),
            team: Default::default(),
            world: 337,
            x: 0,
            y: 0,
            stats: CharacterStats::new_wood(&sc.world.player_tables),
        };
        let root = sc.world.root.lock().unwrap();
        crate::lua_vm::run_script(
            &root,
            &sc.world.player_tables,
            &sc.world.loaded_worlds,
            r"\script\__verify_clear_552.lua",
            "main",
            &mut pv,
        )
    };
    let _ = std::fs::remove_file(&tmp_path);
    let clear_out = clear_res.expect("ClearMap script failed");
    crate::listen::commands::apply_mission_and_npc_ops(&sc.world, "", &clear_out, 200);
    let (n337, n338, g337, g338) = {
        let npcs = sc.world.npcs.lock().unwrap();
        let ground = sc.world.ground_items.lock().unwrap();
        (
            npcs.iter().filter(|n| n.world == 337).count(),
            npcs.iter().filter(|n| n.world == 338).count(),
            ground.iter().filter(|g| g.world == 337).count(),
            ground.iter().filter(|g| g.world == 338).count(),
        )
    };
    report.record(
        "ClearMapNpc/ClearMapTrap/ClearMapObj chỉ dọn map 337",
        "n337=0, n338>=1, g337=0, g338=1",
        format!("n337={n337}, n338={n338}, g337={g337}, g338={g338}"),
        n337 == 0 && n338 >= 1 && g337 == 0 && g338 == 1,
        String::new(),
    );

    // 6. South boatman dialog: open -> offers boarding; time elapsed (>= 10 min) -> rejected.
    let boatman = r"\script\trung_nguyen_bac_khu\phong_lang_do\npc\south_boatman1.lua";
    let open_res = {
        let mut pv = crate::lua_vm::ScriptPlayerView {
            name: "KhachThuyen1".into(),
            team: Default::default(),
            world: 336,
            x: 0,
            y: 0,
            stats: CharacterStats::new_wood(&sc.world.player_tables),
        };
        let snap = crate::listen::commands::build_lua_world_snapshot(&sc.world, "fld_p1");
        let _g = crate::lua_vm::push_world_snapshot(snap);
        let root = sc.world.root.lock().unwrap();
        crate::lua_vm::run_script(
            &root,
            &sc.world.player_tables,
            &sc.world.loaded_worlds,
            boatman,
            "main",
            &mut pv,
        )
    }
    .expect("south_boatman1 open");
    let offers_board = matches!(
        open_res.dialog.as_ref(),
        Some(crate::lua_vm::LuaDialog::Select { options, .. })
            if options.iter().any(|(_, cb)| cb.contains("fld_wanttakeboat"))
    );

    {
        let mut mgr = sc.world.missions.lock().unwrap();
        mgr.set_world_value(337, 2, 10);
        if let Some(m) = mgr.get_mut(337, 15) {
            m.set_value(2, 10);
        }
    }
    let late_res = {
        let mut pv = crate::lua_vm::ScriptPlayerView {
            name: "KhachThuyen1".into(),
            team: Default::default(),
            world: 336,
            x: 0,
            y: 0,
            stats: CharacterStats::new_wood(&sc.world.player_tables),
        };
        let snap = crate::listen::commands::build_lua_world_snapshot(&sc.world, "fld_p1");
        let _g = crate::lua_vm::push_world_snapshot(snap);
        let root = sc.world.root.lock().unwrap();
        crate::lua_vm::run_script(
            &root,
            &sc.world.player_tables,
            &sc.world.loaded_worlds,
            boatman,
            "main",
            &mut pv,
        )
    }
    .expect("south_boatman1 late");
    let rejected_late = matches!(
        late_res.dialog.as_ref(),
        Some(crate::lua_vm::LuaDialog::Select { text, options })
            if options.is_empty() && text.contains("xuất phát")
    );
    report.record(
        "Thuyền phu bờ Nam: còn giờ cho lên thuyền, hết 10 phút từ chối",
        "offers_board=true, rejected_late=true",
        format!("offers_board={offers_board}, rejected_late={rejected_late}"),
        offers_board && rejected_late,
        format!("open={:?} late={:?}", open_res.dialog, late_res.dialog),
    );

    report.assert_all_passed();
}
