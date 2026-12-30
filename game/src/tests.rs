//! The rules with a made-up fighter, then every fighter and arena of a built pak (OK_BUDOKAI3_PAK).
use super::*;
use fight::{Act, HP, KI};
use glam::{Vec2, Vec3};
use kumite_sdk::{Call, button::*};
use moves::{Command, Move, Row, Strike, id};

/// A motion of so many frames, without a way.
fn motion(ticks: f32) -> Move {
    Move { ticks, cancel: ticks, end: ticks, root: vec![Vec2::ZERO], fire: 10., ..Default::default() }
}
fn strike(hit: usize) -> Move {
    let path = vec![Vec3::new(0., 1.1, 0.7); 5];
    let strikes = vec![Strike { from: 8., to: 12., hit, flags: 1, size: 0.3, path }];
    Move { strikes, cancel: 20., ..motion(30.) }
}
fn command(way: u16, buttons: u16, state: u16, ground: u16, next: Vec<usize>) -> Command {
    Command { way, buttons, from: 10., to: 22., state, ground, air: ground, next, ..Default::default() }
}
/// P and then P; ahead K throws up; P+K sends away; E a blast; ahead E a beam; P+G a throw.
fn kit() -> Arc<Kit> {
    let light: [Row; 8] = [0, 1, 2, 3, 4, 5, 6, 7].map(|k| if k == 5 { (0, 4, 0, 0., 0.) } else { (50, 0, 7, 0., 0.) });
    let mut up = [(60, 1, 0, 0.3, 1.5); 8];
    up[5] = (0, 4, 0, 0., 0.);
    let mut away = [(80, 2, 3, 60., 0.); 8];
    away[5] = (0, 0, 31, 0., 0.); // breaks a guard
    let grab = [(0, 3, 20, 0., 0.); 8];
    let mut k = Kit { tall: 1.5, hits: vec![light, up, away, grab], forms: 2, ..Default::default() };
    k.commands = vec![
        command(0, P, 1, 0x200, vec![1]),
        command(0, P, 0, 0x201, vec![]),
        command(1, K, 1, 0x202, vec![]),
        command(0, P | K, 1, 0x203, vec![]),
        Command { flags: Command::BLAST, cost: 350., ..command(0, E, 1, 0x204, vec![]) },
        Command { flags: Command::DEATH, ..command(1, E, 1, 0x205, vec![]) },
        command(0, fight::THROW, 1, 0x206, vec![]),
        Command { flags: Command::TRANSFORM, ..command(0, fight::FORM, 1, id::POWER, vec![]) },
        Command { flags: Command::HYPER, ..command(0, fight::ALL, 1, 0x207, vec![]) },
        Command { flags: Command::ULTIMATE | 2, ..command(0, fight::ALL, 0x8001, 0x208, vec![]) },
    ];
    k.roots = vec![0, 2, 3, 4, 5, 6, 7, 8, 9];
    for i in (0..=22).chain(34..=53).chain(64..=160) {
        k.moves.insert(i, motion(30.));
    }
    for (i, hit) in [(0x200, 0), (0x201, 0), (0x202, 1), (0x203, 2), (0x206, 3), (0x208, 3)] {
        k.moves.insert(i, strike(hit));
    }
    for i in [0x204, 0x205, 0x207, id::POWER, id::POWER + 8, id::POWER + 16] {
        k.moves.insert(i, motion(40.));
    }
    Arc::new(k)
}
/// A fight at arm's length, with its rules but no clock.
fn close() -> Fight {
    let mut f = Fight::new(vec![kit(), kit()], &[0, 1], true);
    f.players[0].pos.x = -0.45;
    f.players[1].pos.x = 0.45;
    f
}
fn run(f: &mut Fight, ticks: u32, pads: [u16; 2]) {
    (0..ticks).for_each(|_| f.tick(&pads));
}

#[test]
fn a_blow_lands_and_a_guard_holds() {
    let mut f = close();
    f.tick(&[P, 0]);
    run(&mut f, 14, [0; 2]);
    assert_eq!((f.players[1].act, f.players[1].hp), (Act::Hurt, HP - 50));
    let mut f = close();
    run(&mut f, 3, [0, G]);
    f.tick(&[P, G]);
    run(&mut f, 14, [0, G]);
    assert_eq!((f.players[1].act, f.players[1].hp), (Act::Block, HP - 5), "a guard costs a tenth");
    let mut far = Fight::new(vec![kit(), kit()], &[0, 1], true);
    far.tick(&[P, 0]);
    run(&mut far, 60, [0; 2]);
    assert_eq!((far.players[1].hp, far.players[0].act), (HP, Act::Free));
}

#[test]
fn a_series_goes_on_only_inside_its_time() {
    for (wait, goes) in [(12, true), (26, false)] {
        let mut f = close();
        f.tick(&[P, 0]);
        while f.players[0].frame < wait as f32 && f.players[0].act == Act::Attack {
            f.tick(&[0; 2]);
        }
        f.tick(&[P, 0]);
        run(&mut f, 2, [0; 2]);
        assert_eq!(f.players[0].id == 0x201, goes, "{wait}");
    }
}

#[test]
fn buttons_a_moment_apart_are_together() {
    let mut f = close();
    f.tick(&[P, 0]);
    f.tick(&[P | K, 0]);
    assert_eq!(f.players[0].id, 0x203);
    run(&mut f, 12, [0; 2]);
    assert_eq!(f.players[1].act, Act::Blown);
    // One who was sent flying lies, and gets up.
    run(&mut f, 260, [0; 2]);
    assert_eq!((f.players[1].act, f.players[1].y), (Act::Free, 0.));
}

#[test]
fn what_is_thrown_up_comes_down() {
    let mut f = close();
    f.tick(&[RIGHT | K, 0]);
    let mut high = 0f32;
    for _ in 0..90 {
        f.tick(&[0; 2]);
        high = high.max(f.players[1].y);
    }
    assert!((1.0..3.).contains(&high), "{high}");
    assert_eq!(f.players[1].act, Act::Down(false));
}

#[test]
fn energy_costs_ki_and_flies() {
    let mut f = Fight::new(vec![kit(), kit()], &[0, 1], true);
    f.tick(&[E, 0]);
    assert!((f.players[0].ki - (3. * KI - 350.)).abs() < 10.);
    run(&mut f, 60, [0; 2]);
    assert!(f.players[1].hp < HP);
    f.players[0].ki = 100.;
    run(&mut f, 60, [0; 2]);
    f.players[0].ki = 100.;
    f.tick(&[E, 0]);
    assert_eq!(f.players[0].act, Act::Free, "none is left");
    f.players[0].ki = 3. * KI;
    run(&mut f, 20, [0; 2]);
    f.tick(&[E | RIGHT, 0]);
    run(&mut f, 40, [0; 2]);
    assert_eq!(f.players[1].act, Act::Blown, "a beam");
}

#[test]
fn a_throw_passes_a_guard_and_a_strong_blow_breaks_it() {
    for buttons in [fight::THROW, P | K] {
        let mut f = close();
        run(&mut f, 3, [0, G]);
        f.tick(&[buttons, G]);
        run(&mut f, 14, [0, G]);
        assert!(!matches!(f.players[1].act, Act::Guard | Act::Block), "{buttons}");
    }
}

#[test]
fn forms_and_the_hyper_mode_need_ki() {
    let mut f = close();
    f.tick(&[fight::FORM, 0]);
    run(&mut f, 160, [0; 2]);
    assert_eq!(f.players[0].form, 0);
    f.players[0].ki = 5. * KI;
    f.tick(&[fight::FORM, 0]);
    run(&mut f, 160, [0; 2]);
    assert_eq!((f.players[0].form, f.players[0].base()), (1, 4. * KI));
    f.tick(&[fight::ALL, 0]);
    run(&mut f, 60, [0; 2]);
    assert!(f.players[0].hyper);
    f.players[1].pos = f.players[0].pos + Vec2::new(0.9, 0.);
    let hp = f.players[1].hp;
    f.tick(&[fight::ALL, 0]);
    run(&mut f, 230, [0; 2]);
    assert!(f.players[1].hp < hp - 800, "the ultimate");
    assert!(!f.players[0].hyper && f.ultimate.is_none());
}

#[test]
fn all_buttons_may_be_held_a_while() {
    for (buttons, id) in [(fight::FORM, id::POWER), (fight::ALL, 0x207), (fight::THROW, 0x206), (P | K, 0x203)] {
        for hold in [1, 4, 12] {
            let mut f = Fight::new(vec![kit(), kit()], &[0, 1], true);
            f.players[0].ki = fight::FULL;
            run(&mut f, 40, [0; 2]);
            f.players[0].ki = fight::FULL;
            run(&mut f, hold, [buttons, 0]);
            f.tick(&[0; 2]);
            assert_eq!(f.players[0].id, id, "{buttons} for {hold}");
        }
    }
}

#[test]
fn steps_dashes_and_the_edge() {
    let mut f = Fight::new(vec![kit(), kit()], &[0, 1], true);
    f.tick(&[LEFT, 0]);
    f.tick(&[0; 2]);
    f.tick(&[LEFT, 0]);
    assert_eq!(f.players[0].act, Act::Step);
    run(&mut f, 60, [LEFT, 0]);
    assert_eq!(f.players[0].act, Act::Dash(false));
    run(&mut f, 200, [LEFT, 0]);
    assert!((f.players[0].pos.length() - fight::ROOM).abs() < 0.1);
    // Back twice in the guard gathers ki.
    let ki = f.players[0].ki;
    run(&mut f, 3, [0; 2]);
    for pad in [G, G | LEFT, G, G | LEFT] {
        f.tick(&[pad, 0]);
    }
    run(&mut f, 60, [G | LEFT, 0]);
    assert_eq!(f.players[0].act, Act::Charge);
    assert!(f.players[0].ki > ki + KI);
}

#[test]
fn four_fight_until_one_team_stands() {
    for (teams, seed) in [([0, 1, 0, 1], 5), ([0, 1, 2, 3], 9)] {
        let mut f = Fight::new((0..4).map(|_| kit()).collect(), &teams, false);
        let mut cpu = [1, 2, 3, 4].map(|k| Cpu::new(k * seed));
        for _ in 0..60 * 120 {
            let pads: Vec<u16> = (0..4).map(|i| cpu[i].pad(&f, i)).collect();
            f.tick(&pads);
            assert!(f.players.iter().all(|p| p.pos.is_finite() && p.pos.length() < fight::ROOM + 0.01));
            assert!(f.players.iter().all(|p| f.players[p.foe].team != p.team));
        }
        assert!(matches!(f.phase, Phase::Over(_)));
    }
}

/// The game with the pak's files; nothing is shown.
fn on_pak() -> Option<Budokai3> {
    let file = std::fs::File::open(std::env::var_os("OK_BUDOKAI3_PAK")?).unwrap();
    let mut pak = kumite_pak::Pak::open(std::io::BufReader::new(file)).unwrap();
    sdk::set_handler(move |call| match call {
        Call::FileSize(name) => postcard::to_allocvec(&pak.size(name)?).ok(),
        Call::FileRead { path, from, len } => pak.read_part(path, from, len).ok(),
        Call::MusicFile(m) => pak.exists(m.path).then(Vec::new),
        Call::Random => postcard::to_allocvec(&4u64).ok(),
        Call::Mesh { vertices, .. } | Call::MeshMove { vertices, .. } => {
            assert!(vertices.as_chunks::<4>().0.iter().all(|v| f32::from_le_bytes(*v).is_finite()));
            Some(vec![])
        }
        Call::Exit(e) | Call::Log(e) => panic!("{e}"),
        _ => Some(vec![]),
    });
    Some(Budokai3::open().unwrap())
}

/// A share of the fighters, so the shares run at the same time.
fn fighters(share: usize) {
    let Some(mut g) = on_pak() else { return };
    assert_eq!((g.index.fighters.len(), g.index.arenas.len()), (47, 16));
    let mut wrong = vec![];
    for id in (0..47).filter(|i| i % 4 == share) {
        let name = g.index.fighters[id].name.clone();
        g.mode = Mode::Watch;
        g.picks[0] = Pick { id, model: 0 };
        g.picks[1] = Pick { id: 46 - id, model: 0 };
        g.go(Page::Loading);
        while g.page == Page::Loading {
            g.tick(&Input::default()).unwrap();
        }
        let kit = g.view.actors[0].kit.clone().unwrap();
        let kinds = |flag| kit.commands.iter().any(|c| c.is(flag));
        println!("{name}: {:.2} m, {} commands, {} moves", kit.tall, kit.commands.len(), kit.moves.len());
        assert!((0.6..2.6).contains(&kit.tall), "{name} is {} m tall", kit.tall);
        assert!(kit.roots.len() > 10 && kinds(Command::DEATH) && kinds(Command::HYPER), "{name}");
        let first = |way, buttons| {
            let c = kit.roots.iter().map(|n| &kit.commands[*n]);
            c.clone().find(|c| (c.way, c.buttons, c.state) == (way, buttons, 1)).map(|c| kit.get(c.ground))
        };
        for (way, buttons) in [(0, P), (0, K), (1, P), (1, K)] {
            let s = first(way, buttons).and_then(|m| m.strikes.first());
            // It reaches ahead, no lower than the floor.
            if !s.is_some_and(|s| s.path.iter().any(|p| p.z + s.size > 0.4 && p.y > -0.1)) {
                wrong.push(format!("{name}: {way} {buttons} {s:?}"));
            }
        }
        let model = &mut g.view.actors[0].forms[0];
        let feet = ["LFOOT1", "RFOOT1"].map(|n| model.node(n).unwrap());
        for i in [id::STAND, id::GUARD, id::WALK, id::BACK, id::STEP, id::ASIDE, id::TAUNT, id::WIN, id::RISE] {
            let m = kit.get(i);
            for k in 0..=6 {
                let size = glam::Mat4::from_scale(Vec3::splat(model::SCALE));
                let world = model.world(size, &[(m.clip, m.ticks / 60. * k as f32 / 6.)]).unwrap();
                let low = feet.map(|f| world[f].w_axis.y).into_iter().fold(f32::MAX, f32::min);
                if low < -0.14 {
                    wrong.push(format!("{name}: {i:#x} under the floor by {low:.2}"));
                }
            }
        }
        // Every form is shown in a motion of the fight.
        for form in 0..kit.forms {
            for i in [id::STAND, id::POWER, id::CHARGE, id::HURT + 7] {
                let p = &mut g.fight.as_mut().unwrap().players[0];
                (p.form, p.id, p.frame, p.serial) = (form, i, 12., p.serial + 1);
                g.draw([960., 540.]).unwrap();
                let far = g.view.astray(0, &g.fight.as_ref().unwrap().players[0]);
                if far > 0.03 {
                    wrong.push(format!("{name}: form {form} in {i:#x} is {far:.2} m beside its place"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
#[test]
fn fighters_1() {
    fighters(0);
}
#[test]
fn fighters_2() {
    fighters(1);
}
#[test]
fn fighters_3() {
    fighters(2);
}
#[test]
fn fighters_4() {
    fighters(3);
}

#[test]
fn a_match_in_every_arena() {
    let Some(mut g) = on_pak() else { return };
    for (n, mode) in (0..16).zip([Mode::Watch, Mode::Free, Mode::Team].into_iter().cycle()) {
        (g.mode, g.arena) = (mode, n);
        g.joined = [false; 4];
        g.picks = [n, 46 - n, n + 9, n + 20].map(|id| Pick { id, model: 0 });
        g.go(Page::Loading);
        assert!(g.song.is_some(), "{} has a song", g.index.arenas[n].name);
        for k in 0..700 {
            g.tick(&Input { pads: [u16::from(k == 5); 4], ..Default::default() }).unwrap();
            if k % 10 == 0 {
                g.draw([960., 540.]).unwrap();
            }
        }
        assert_eq!(g.page, Page::Battle);
    }
}

#[test]
fn practice_shows_every_special() {
    let Some(mut g) = on_pak() else { return };
    g.mode = Mode::Practice;
    g.go(Page::Loading);
    while g.page == Page::Loading {
        g.tick(&Input::default()).unwrap();
    }
    (0..400).for_each(|_| g.tick(&Input::default()).unwrap());
    let mut push = |buttons: u16| {
        let mut seen = vec![];
        for k in 0..240 {
            let pad = if k < 5 { buttons } else { 0 };
            g.tick(&Input { pads: [pad, 0, 0, 0], ..Default::default() }).unwrap();
            let p = &g.fight.as_ref().unwrap().players[0];
            if seen.last() != Some(&(p.act, p.id)) {
                seen.push((p.act, p.id));
            }
        }
        let p = &g.fight.as_ref().unwrap().players[0];
        println!(
            "{buttons}: {seen:?} form {} hyper {} commands, forms {}",
            p.form,
            p.hyper,
            g.fight.as_ref().unwrap().kits[0].forms
        );
        (p.form, p.hyper)
    };
    assert_eq!(push(fight::FORM), (1, false));
    assert_eq!(push(fight::ALL), (1, true));
}
