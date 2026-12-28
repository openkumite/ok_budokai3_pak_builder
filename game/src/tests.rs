//! The rules with made-up motions, then every fighter and arena of a built pak (OK_BUDOKAI3_PAK).
use super::*;
use fight::{Act, Phase};
use glam::Vec2;
use kumite_sdk::{Call, button::*};
use moves::{Level, Motion, Strike};

/// A motion of so many ticks that goes so far ahead.
fn motion(clip: usize, ticks: u32, ahead: f32) -> Motion {
    let n = ticks.div_ceil(2);
    let root = (0..=n).map(|k| Vec2::new(0., ahead * k as f32 / n as f32)).collect();
    Motion { clip, ticks, root, ..Default::default() }
}
fn kit() -> Kit {
    let strike = |clip, limb, height| Motion {
        strike: Some(Strike { tick: 16, reach: 0.8, height, share: height / 1.5, limb }),
        ..motion(clip, 46, 0.4)
    };
    let three = |clip: usize, ticks, ahead| [0, 1, 2].map(|k| motion(clip + k, ticks, ahead));
    Kit {
        tall: 1.5,
        stand: motion(0, 60, 0.),
        walk: [motion(1, 48, 2.), motion(2, 52, -1.6), motion(3, 40, 0.), motion(4, 40, 0.), motion(7, 20, 2.)],
        strikes: [0, 1, 2, 3].map(|b| [(1.4, 0), (1., 1), (0.6, 2)].map(|(h, w)| strike(10 + b * 3 + w, b, h))),
        blast: strike(30, 0, 1.3),
        guard: [motion(5, 50, 0.), motion(6, 50, 0.)],
        block: three(40, 36, 0.),
        hurt: three(50, 36, -0.4),
        stagger: three(53, 45, -1.),
        fall: three(60, 50, -1.2),
        down: [motion(70, 60, 0.), motion(71, 60, 0.)],
        rise: [motion(72, 40, 0.), motion(73, 40, 0.)],
        pose: motion(75, 120, 0.),
    }
}
/// A fight with both at arm's length.
fn close() -> Fight {
    let mut f = Fight::new([kit(), kit()], true);
    f.players[0].base.x = -0.45;
    f.players[1].base.x = 0.45;
    f
}
fn run(f: &mut Fight, ticks: u32, pads: [u16; 2]) {
    (0..ticks).for_each(|_| f.tick(pads));
}

#[test]
fn a_strike_lands_and_guards_hold_at_their_height() {
    // Button with direction, the other's pad, whether it is guarded.
    for (strike, pad, guarded) in [
        (1, 0, false),
        (1, RIGHT, true),
        (1, RIGHT | DOWN, false),
        (DOWN | 4, RIGHT, false),
        (DOWN | 4, RIGHT | DOWN, true),
        (RIGHT | 2, RIGHT, true),
        (RIGHT | 2, RIGHT | DOWN, true),
    ] {
        let mut f = close();
        f.tick([strike, pad]);
        run(&mut f, 24, [0, pad]);
        let foe = &f.players[1];
        assert_eq!(
            (foe.act, foe.hp == fight::HP),
            if guarded { (Act::Block, true) } else { (Act::Hurt, false) },
            "{strike} {pad}"
        );
        assert_eq!(f.impact.map(|i| i.blocked), Some(guarded));
    }
    let mut far = Fight::new([kit(), kit()], true);
    far.players[1].base.x = 3.;
    far.tick([1, 0]);
    run(&mut far, 60, [0; 2]);
    assert_eq!((far.players[1].hp, far.players[0].act), (fight::HP, Act::Stand));
}

#[test]
fn three_hits_knock_down_and_the_fallen_get_up() {
    let mut f = close();
    for button in [1, 2, 4] {
        f.tick([button, 0]);
        run(&mut f, 26, [0; 2]);
    }
    assert!(matches!(f.players[1].act, Act::Fall | Act::Down(true)), "{:?}", f.players[1].act);
    let hp = f.players[1].hp;
    f.tick([8, 0]);
    run(&mut f, 30, [0; 2]);
    assert_eq!(f.players[1].hp, hp, "no strikes on the fallen");
    run(&mut f, 200, [0; 2]);
    assert!(f.players.iter().all(|p| p.act == Act::Stand && p.combo == 0));
    // They look at each other again.
    let ahead = fight::turned(Vec2::Y, f.players[1].turn);
    assert!(ahead.dot((f.players[0].pos() - f.players[1].pos()).normalize()) > 0.99);
}

#[test]
fn both_punches_shoot_and_a_guard_or_a_step_saves() {
    // The other's pad, what comes of it.
    for (pad, act) in [(0, Act::Hurt), (RIGHT, Act::Block), (UP, Act::Walk(3))] {
        let mut f = Fight::new([kit(), kit()], true);
        f.tick([3, 0]);
        let mut worst = Act::Stand;
        for _ in 0..70 {
            f.tick([0, pad]);
            if matches!(f.players[1].act, Act::Hurt | Act::Block) || f.players[1].act == act {
                worst = f.players[1].act;
            }
        }
        assert_eq!(worst, act, "{pad}");
    }
    let mut f = Fight::new([kit(), kit()], true);
    f.players[1].base.x = 6.;
    f.tick([3, 0]);
    run(&mut f, 47, [0; 2]);
    assert!(f.players[0].ball.is_some() && f.players[0].act == Act::Stand);
    f.tick([3, 0]);
    assert_ne!(f.players[0].act, Act::Blast, "one at a time");
}

#[test]
fn the_arena_holds_and_rounds_end() {
    let mut f = Fight::new([kit(), kit()], false);
    assert_eq!(f.phase, Phase::Intro);
    f.tick([1, 0]);
    run(&mut f, 110, [0; 2]);
    assert_eq!(f.phase, Phase::Fight);
    run(&mut f, 400, [LEFT, RIGHT]);
    let [a, b] = [0, 1].map(|i| f.players[i].pos());
    assert!((a.x + fight::ROOM).abs() < 0.1 && (b.x - fight::ROOM).abs() < 0.1, "stopped at the edge: {a} {b}");
    f.players[1].hp = 40;
    run(&mut f, 62 * 60, [0; 2]);
    assert_eq!(f.wins, [1, 0], "more health at time up");
    assert_eq!((f.round, f.players[1].hp), (2, fight::HP));
}

#[test]
fn the_computer_finishes_a_match() {
    let mut f = Fight::new([kit(), kit()], false);
    let mut cpu = [Cpu::new(1), Cpu::new(2)];
    for _ in 0..60 * 60 * 6 {
        let pads = [cpu[0].pad(&f, 0), cpu[1].pad(&f, 1)];
        f.tick(pads);
        assert!(f.players.iter().all(|p| p.pos().is_finite() && p.pos().length() < fight::ROOM + 0.01));
        if f.finished() {
            return;
        }
    }
    panic!("no winner: {:?}", f.wins);
}

/// The game with the pak's files; nothing is shown.
fn on_pak() -> Option<Budokai3> {
    let file = std::fs::File::open(std::env::var_os("OK_BUDOKAI3_PAK")?).unwrap();
    let mut pak = kumite_pak::Pak::open(std::io::BufReader::new(file)).unwrap();
    sdk::set_handler(move |call| match call {
        Call::FileSize(name) => postcard::to_allocvec(&pak.size(name)?).ok(),
        Call::FileRead { path, from, len } => pak.read_part(path, from, len).ok(),
        Call::MusicFile(m) => pak.exists(m.path).then(Vec::new),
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
    let mut under = vec![];
    for id in (0..47).filter(|i| i % 4 == share) {
        let name = g.index.fighters[id].name.clone();
        for model in 0..g.index.fighters[id].models.len() {
            g.picks[0] = Pick { id, model };
            g.pictures().unwrap();
            g.view.load(0, &g.index.fighters[id], model).unwrap();
        }
        let view::View { common: Some(common), fighters: [Some(m), _], .. } = &mut g.view else { panic!("{name}") };
        let kit = Kit::new(m, common).unwrap();
        println!("{name}: {:.2} m, pose {}", kit.tall, m.names[kit.pose.clip]);
        for (way, level) in moves::LEVELS.iter().enumerate() {
            for (b, k) in kit.strikes.iter().map(|k| &k[way]).enumerate() {
                let s = k.strike.unwrap();
                println!("  {b} {level:?} {} {s:.2?} {}", m.names[k.clip], s.damage());
            }
        }
        assert!((0.6..2.6).contains(&kit.tall), "{name} is {} m tall", kit.tall);
        assert!(kit.walk[2].root(1000).x > 0.3 && kit.walk[3].root(1000).x < -0.3, "{name} sidesteps");
        assert!(kit.strikes[0][0].strike.unwrap().level() != Level::Low);
        let feet = ["LFOOT1", "RFOOT1"].map(|n| m.node(n).unwrap());
        let one = [&kit.stand, &kit.blast, &kit.pose].into_iter().chain(&kit.walk).chain(kit.strikes.iter().flatten());
        let taken = kit.guard.iter().chain(&kit.block).chain(&kit.hurt).chain(&kit.stagger).chain(&kit.fall);
        for motion in one.chain(taken).chain(&kit.down).chain(&kit.rise) {
            for k in 0..=8 {
                let secs = m.secs(motion.clip).unwrap() * k as f32 / 8.;
                let size = glam::Mat4::from_scale(glam::Vec3::splat(model::SCALE));
                let world = m.world(size, &[(motion.clip, secs)]).unwrap();
                let low = feet.map(|f| world[f].w_axis.y).into_iter().fold(f32::MAX, f32::min);
                if low < -0.12 {
                    under.push(format!("{name}: {} at {secs:.2}: {low:.2}", m.names[motion.clip]));
                }
            }
        }
        // A second kit of a model already read is the same: nothing is fitted twice.
        let again = Kit::new(m, common).unwrap();
        assert!(
            (again.tall - kit.tall).abs() < 1e-3 && again.fall[0].root(1000).distance(kit.fall[0].root(1000)) < 1e-3
        );
        for clip in 0..m.names.len() {
            let secs = m.secs(clip).unwrap();
            assert!(m.world(glam::Mat4::IDENTITY, &[(clip, secs / 2.)]).unwrap().iter().all(|w| w.is_finite()));
        }
    }
    assert!(under.is_empty(), "feet under the floor: {under:#?}");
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
    g.mode = WATCH;
    for arena in 0..16 {
        g.arena = arena;
        g.picks = [Pick { id: arena, model: 0 }, Pick { id: 46 - arena, model: 0 }];
        g.go(Page::Loading);
        assert!(g.song.is_some(), "{} has a song", g.index.arenas[arena].name);
        for k in 0..900 {
            g.tick(&Input { pads: [u16::from(k == 5); 4], ..Default::default() }).unwrap();
            if k % 10 == 0 {
                g.draw([960., 540.]).unwrap();
            }
        }
        assert_eq!(g.page, Page::Battle);
    }
}
