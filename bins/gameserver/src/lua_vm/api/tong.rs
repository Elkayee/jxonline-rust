//! SHXT guild (`KPlayerTong`) Lua APIs matching `re/dump/jx_linux_y`:
//! - `CreateTong` (`LuaOpenTong` `0x0812b300`) + alias `OpenTong`
//! - `GetTong` (`0x0812ae20`) -> `(tong_name, flag)`
//! - `GetTongName` (`0x0812aea0`) -> `(tong_name, tong_name_id)`
//! - `GetTongCamp` (`0x08126810`) -> `camp`
//! - `GetTongFigure` (`0x08137940`) -> `figure` (`-1` when not in a guild)
//! - `GetTongMaster` (`0x08135470`) -> `master_name`
//! - `GetTongMemberCount` (`0x0812b000`) -> `count`
//! - `ForceLeaveTong` (`0x08122d30`) -> `1` if left, `0` if not in a guild
//! - `Msg2Tong` (`0x0812e560`) -> broadcasts message to all online members in the same guild

use super::*;
use std::cell::RefCell;

/// Read-only snapshot of one guild exposed to Lua scripts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScriptTongInfo {
    pub camp: i32,
    pub master: String,
    pub member_count: usize,
}

thread_local! {
    static TONG_SNAPSHOT: RefCell<Option<HashMap<String, ScriptTongInfo>>> = const { RefCell::new(None) };
}

/// Snapshot current `TongManager` for Lua API lookups during `f`.
pub fn with_tong_snapshot<R>(tongs: HashMap<String, ScriptTongInfo>, f: impl FnOnce() -> R) -> R {
    let prev = TONG_SNAPSHOT.with(|s| s.borrow_mut().replace(tongs));
    let out = f();
    TONG_SNAPSHOT.with(|s| *s.borrow_mut() = prev);
    out
}

pub(crate) fn current_tong_snapshot() -> HashMap<String, ScriptTongInfo> {
    TONG_SNAPSHOT.with(|s| s.borrow().clone().unwrap_or_default())
}

fn push_string(lib: &LuaLib, l: *mut c_void, s: &str) {
    unsafe {
        (lib.pushlstring)(l, s.as_ptr() as *const c_char, s.len());
    }
}

// `LuaOpenTong` (`0x0812b300`), registered as `CreateTong` (and alias `OpenTong`).
lua_cb!(cb_open_tong, |ctx, lib, l| {
    if let Some(slot) = ctx.cur_slot_mut(l) {
        slot.outcome.open_tong_create = true;
    }
    0
});

// `LuaGetTong` (`0x0812ae20`): returns `(tong_name, flag)`.
lua_cb!(cb_get_tong, |ctx, lib, l| {
    let Some(player) = ctx.cur_player(l) else {
        push_string(lib, l, "");
        (lib.pushinteger)(l, 0);
        return 2;
    };
    let name = &player.stats.tong_name;
    let flag = if name.is_empty() { 0 } else { 1 };
    push_string(lib, l, name);
    (lib.pushinteger)(l, flag);
    2
});

// `LuaGetTongName` (`0x0812aea0`): returns `(tong_name, tong_name_id)`.
lua_cb!(cb_get_tong_name, |ctx, lib, l| {
    let Some(player) = ctx.cur_player(l) else {
        push_string(lib, l, "");
        (lib.pushinteger)(l, 0);
        return 2;
    };
    let name = &player.stats.tong_name;
    let id = crate::tong::tong_name_id(name);
    push_string(lib, l, name);
    (lib.pushinteger)(l, id as i64);
    2
});

// `LuaGetTongCamp` (`0x08126810`): returns guild camp (`0` when not in a guild).
lua_cb!(cb_get_tong_camp, |ctx, lib, l| {
    let camp = ctx
        .cur_player(l)
        .filter(|p| !p.stats.tong_name.is_empty())
        .and_then(|p| ctx.tongs.get(&p.stats.tong_name))
        .map(|t| t.camp as i64)
        .unwrap_or(0);
    (lib.pushinteger)(l, camp);
    1
});

// `LuaGetTongFigure` (`0x08137940`): returns figure (`-1` when not in a guild, `0..=3` otherwise).
lua_cb!(cb_get_tong_figure, |ctx, lib, l| {
    let fig = ctx
        .cur_player(l)
        .filter(|p| !p.stats.tong_name.is_empty())
        .and_then(|p| p.stats.tong_figure)
        .map(|f| f.as_u8() as i64)
        .unwrap_or(-1);
    (lib.pushinteger)(l, fig);
    1
});

// `LuaGetTongMaster` (`0x08135470`): returns guild master name (`""` when not in a guild).
lua_cb!(cb_get_tong_master, |ctx, lib, l| {
    let master = ctx
        .cur_player(l)
        .filter(|p| !p.stats.tong_name.is_empty())
        .and_then(|p| ctx.tongs.get(&p.stats.tong_name))
        .map(|t| t.master.as_str())
        .unwrap_or("");
    push_string(lib, l, master);
    1
});

// `LuaGetTongMemberCount` (`0x0812b000`): returns member count (`0` when not in a guild).
lua_cb!(cb_get_tong_member_count, |ctx, lib, l| {
    let count = ctx
        .cur_player(l)
        .filter(|p| !p.stats.tong_name.is_empty())
        .and_then(|p| ctx.tongs.get(&p.stats.tong_name))
        .map(|t| t.member_count as i64)
        .unwrap_or(0);
    (lib.pushinteger)(l, count);
    1
});

// `LuaForceLeaveTong` (`0x08122d30`): force-leaves current guild, returning `1` on success.
lua_cb!(cb_force_leave_tong, |ctx, lib, l| {
    let Some(slot) = ctx.cur_slot_mut(l) else {
        (lib.pushinteger)(l, 0);
        return 1;
    };
    if slot.view.stats.tong_name.is_empty() {
        (lib.pushinteger)(l, 0);
        return 1;
    }
    slot.outcome.force_leave_tong = true;
    slot.view.stats.tong_name.clear();
    slot.view.stats.tong_figure = None;
    slot.view.stats.tong_joined_at_unix = 0;
    slot.view.stats.camp = crate::tong::CAMP_FREE;
    slot.view.stats.cur_camp = crate::tong::CAMP_FREE;
    (lib.pushinteger)(l, 1);
    1
});

// `LuaMsg2Tong` (`0x0812e560`): queues a guild chat message for all online members.
lua_cb!(cb_msg2tong, |ctx, lib, l| {
    let Some(msg) = read_str(lib, l, 1).filter(|s| !s.trim().is_empty()) else {
        return 0;
    };
    let Some(slot) = ctx.cur_slot_mut(l) else {
        return 0;
    };
    if slot.view.stats.tong_name.is_empty() {
        return 0;
    }
    slot.outcome.tong_messages.push(msg);
    0
});

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lua_vm::{register_jx_api, LuaState, PlayerSlot, ScriptCtx, ScriptPlayerView};
    use crate::pk;
    use jx_role::TongFigure;
    use std::path::Path;

    fn run_tong_lua(pv: &mut ScriptPlayerView, tongs: HashMap<String, ScriptTongInfo>, src: &str) -> ScriptOutcome {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/server");
        let root = DataRoot::open(path).expect("server data");
        let tables = pk::tests::tables();
        let loaded_worlds = HashMap::new();
        let st = LuaState::new().expect("lua state");
        register_jx_api(&st);
        let pid = 1u32;
        let mut ctx = ScriptCtx {
            lib: lua_lib().expect("lib"),
            root: &root,
            tables: &tables,
            loaded_worlds: &loaded_worlds,
            included: HashSet::new(),
            tab_files: HashMap::new(),
            ini_files: HashMap::new(),
            caller_pid: pid,
            players: HashMap::from([(pid, PlayerSlot::new(pv.clone()))]),
            world_broadcasts: Vec::new(),
            world_mission_ops: Vec::new(),
            world_npc_ops: Vec::new(),
            world_battle_ops: Vec::new(),
            world_map_ops: Vec::new(),
            next_pending_npc_id: 0x7000_0001,
            return_int: None,
            str_stack: Vec::new(),
            rand_seed: 1,
            bench: None,
            tongs,
        };
        unsafe {
            let lib = ctx.lib;
            (lib.pushlightuserdata)(st.ptr, &mut ctx as *mut _ as *mut c_void);
            (lib.setglobal)(st.ptr, CTX_GLOBAL.as_ptr() as *const c_char);
            (lib.pushnumber)(st.ptr, pid as f64);
            (lib.setglobal)(st.ptr, c"PlayerIndex".as_ptr());
            st.exec_chunk("test_tong_lua", src).expect("load chunk");
            let _ = (lib.getglobal)(st.ptr, b"main\0".as_ptr() as *const c_char);
            let rc = (lib.pcallk)(st.ptr, 0, 0, 0, 0, ptr::null());
            assert_eq!(rc, 0, "lua pcall failed");
        }
        let slot = ctx.players.remove(&pid).unwrap();
        *pv = slot.view;
        slot.outcome
    }

    #[cfg_attr(no_server_data, ignore = "cần data/server")]
    #[test]
    fn lua_tong_apis_match_shxt_contract() {
        let tables = pk::tests::tables();
        let mut stats = CharacterStats::new_wood(&tables);
        stats.tong_name = "Hắc Hổ".into();
        stats.tong_figure = Some(TongFigure::Director);
        stats.camp = 1;
        stats.cur_camp = 1;
        let mut pv = ScriptPlayerView {
            name: "TruongLao".into(),
            team: Default::default(),
            world: 53,
            x: 0,
            y: 0,
            stats,
        };
        let mut tongs = HashMap::new();
        tongs.insert(
            "Hắc Hổ".into(),
            ScriptTongInfo {
                camp: 1,
                master: "BangChu".into(),
                member_count: 7,
            },
        );
        let outcome = run_tong_lua(
            &mut pv,
            tongs,
            r#"
            function main()
                local n1, f = GetTong()
                local n2, id = GetTongName()
                local camp = GetTongCamp()
                local fig = GetTongFigure()
                local master = GetTongMaster()
                local cnt = GetTongMemberCount()
                Msg2Player(n1 .. "|" .. f .. "|" .. n2 .. "|" .. id .. "|" .. camp .. "|" .. fig .. "|" .. master .. "|" .. cnt)
                CreateTong()
                Msg2Tong("Anh em tap trung!")
                local left = ForceLeaveTong()
                local n3, f3 = GetTong()
                Msg2Player(left .. "|" .. n3 .. "|" .. f3 .. "|" .. GetTongFigure())
            end
            "#,
        );
        let expected_id = crate::tong::tong_name_id("Hắc Hổ");
        assert_eq!(
            outcome.messages[0],
            format!("Hắc Hổ|1|Hắc Hổ|{expected_id}|1|2|BangChu|7")
        );
        assert_eq!(outcome.messages[1], "1||0|-1");
        assert!(outcome.open_tong_create);
        assert!(outcome.force_leave_tong);
        assert_eq!(outcome.tong_messages, vec!["Anh em tap trung!".to_string()]);
        assert!(pv.stats.tong_name.is_empty());
        assert_eq!(pv.stats.camp, crate::tong::CAMP_FREE);
    }

    #[cfg_attr(no_server_data, ignore = "cần data/server")]
    #[test]
    fn lua_tong_apis_when_no_guild() {
        let tables = pk::tests::tables();
        let mut pv = ScriptPlayerView {
            name: "LangKhach".into(),
            team: Default::default(),
            world: 53,
            x: 0,
            y: 0,
            stats: CharacterStats::new_wood(&tables),
        };
        let outcome = run_tong_lua(
            &mut pv,
            HashMap::new(),
            r#"
            function main()
                local n, f = GetTong()
                local n2, id = GetTongName()
                Msg2Player(n .. "|" .. f .. "|" .. n2 .. "|" .. id .. "|" .. GetTongCamp() .. "|" .. GetTongFigure() .. "|" .. GetTongMaster() .. "|" .. GetTongMemberCount() .. "|" .. ForceLeaveTong())
                OpenTong()
                Msg2Tong("should ignore")
            end
            "#,
        );
        assert_eq!(outcome.messages[0], "|0||0|0|-1||0|0");
        assert!(outcome.open_tong_create);
        assert!(outcome.tong_messages.is_empty());
    }
}
