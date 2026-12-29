use super::*;

#[test]
#[cfg_attr(no_server_data, ignore = "cần data/server")]
fn scenario_kunlun_curses_replenish_and_181_339() {
    let Some(mut sc) = ScenarioWorld::from_server_data(53) else {
        return;
    };
    let mut report = ScenarioReport::new("Côn Lôn: bùa chú 175/392/393/394 và 181 (#339)");

    sc.spawn_player(PlayerCfg {
        faction: "昆仑派",
        series: 4,
        camp: 1,
        fight_state: 1,
        x: 1000,
        y: 1000,
        life: 500,
        mana: 100,
        ..PlayerCfg::new("kl_target", "MucTieu")
    });

    // Apply negative life_replenish_v and mana_replenish_v curse (like 393/394).
    let now = sc.world.frames.load(Ordering::Relaxed);
    sc.with_role_mut("kl_target", |r| {
        r.stats.life_max = 1_000;
        r.stats.life = 500;
        r.stats.mana_max = 1_000;
        r.stats.mana = 100;
        r.status.apply_curse(
            now,
            &crate::player::EvaluatedCurse {
                skill_id: 393,
                duration_frames: 200,
                life_replenish_v: -200,
                mana_replenish_v: -60,
                ..Default::default()
            },
        );
    });

    // Run 30 real server frames (`game_tick` fires 10-frame regen checks): HP clamps at >= 1, MP clamps at 0.
    let mut fx = crate::listen::NpcFx::default();
    for _ in 0..30 {
        crate::listen::game_tick(&sc.world, &mut fx);
    }
    let (hp_after, mp_after) = (sc.role_snapshot("kl_target").0, sc.role_snapshot("kl_target").1);
    report.record(
        "Bùa trừ hồi máu/mana (393/394) áp mỗi 10 frame và dừng ở biên (HP>=1, MP>=0)",
        "hp < 500 && hp >= 1, mp == 0",
        format!("hp={hp_after}, mp={mp_after}"),
        hp_after >= 1 && hp_after < 500 && mp_after == 0,
        String::new(),
    );

    println!("{}", report.to_markdown());
    report.assert_all_passed();
}
