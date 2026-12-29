//! The computer's pad: it decides a few times a second and presses what a player would.
use crate::{
    fight::{Act, FORM, Fight, KI, THROW},
    moves::{Command, E, G},
};
use kumite_sdk::button::{DOWN, UP};

#[derive(Clone)]
pub struct Cpu {
    seed: u32,
    hold: u16,
    wait: u32,
    /// What it presses next, a tick each: taps.
    queue: Vec<u16>,
}

impl Cpu {
    pub fn new(seed: u32) -> Self {
        Self { seed, hold: 0, wait: 0, queue: vec![] }
    }
    fn roll(&mut self) -> u32 {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.seed >> 16) % 100
    }
    fn keep(&mut self, pad: u16, ticks: u32) -> u16 {
        (self.hold, self.wait) = (pad, ticks);
        pad
    }
    pub fn pad(&mut self, f: &Fight, i: usize) -> u16 {
        if let Some(pad) = self.queue.pop() {
            return pad;
        }
        if self.wait > 0 {
            self.wait -= 1;
            return self.hold;
        }
        let (ahead, back) = f.ways(i);
        let (me, kit, gap) = (&f.players[i], &f.kits[i], f.gap(i));
        let foe = &f.players[me.foe];
        let roll = self.roll();
        // On with a series, inside the next one's time.
        if me.act == Act::Attack {
            let next = me.command(kit).map(|c| &c.next).filter(|n| !n.is_empty());
            let Some(next) = next else { return self.keep(0, 3) };
            let c = &kit.commands[next[self.roll() as usize % next.len()]];
            if me.frame < c.from || me.frame > c.to {
                return 0;
            }
            let go = if foe.act == Act::Block { 45 } else { 78 };
            let way = [0, ahead, back][usize::from(c.way.min(2))];
            return if roll < go { self.keep(0, 4).max(c.buttons | way) } else { self.keep(0, 14) };
        }
        if !me.free() && !matches!(me.act, Act::Down(_)) {
            return if matches!(me.act, Act::Blown) && roll < 8 { G } else { 0 };
        }
        // It sees a strike or energy coming more than half the time.
        let near = f.shots.iter().any(|s| s.owner != i && s.at.distance(me.chest(kit)) < 2.2);
        if foe.threat(&f.kits[me.foe]).is_some_and(|t| t < 14.) && gap < 1.9 || near {
            return match roll {
                0..=58 => self.keep(G, 18),
                59..=66 => {
                    self.queue = vec![G | if roll % 2 == 0 { UP } else { DOWN }];
                    self.keep(G, 6)
                }
                _ => self.keep(0, 10),
            };
        }
        if matches!(foe.act, Act::Blown) && gap > 1.4 && foe.hp > 0 && roll < 40 {
            return self.keep(0, 10).max(E);
        }
        if matches!(foe.act, Act::Down(_) | Act::Rise) || foe.hp <= 0 {
            return match roll {
                0..=45 if gap > 1.5 && me.ki < 5. * KI => self.charge(back),
                46..=60 => self.keep(back, 16),
                _ => self.keep(0, 12),
            };
        }
        if me.form + 1 < kit.forms && me.ki >= (4. + me.form as f32) * KI && roll < 35 {
            return self.keep(0, 20).max(FORM);
        }
        if me.hyper && gap < 2.2 && roll < 30 {
            return self.keep(0, 20).max(crate::fight::ALL);
        }
        if gap > 2.2 {
            let death: Vec<&Command> = (kit.roots.iter().map(|n| &kit.commands[*n]))
                .filter(|c| c.is(Command::DEATH) && c.state == 1 && c.buttons == E)
                .collect();
            return match roll {
                0..=11 => self.keep(0, 16).max(E),
                12..=17 if me.ki >= 3.4 * KI && !death.is_empty() => {
                    let way = [0, ahead, back][usize::from(death[self.roll() as usize % death.len()].way.min(2))];
                    self.keep(0, 40).max(E | way)
                }
                18..=50 if me.act == Act::Dash(true) => self.keep(ahead, 10),
                18..=50 => {
                    // Two taps: a rush.
                    self.queue = vec![0];
                    (self.hold, self.wait) = (ahead, 26);
                    ahead
                }
                51..=58 if me.ki < 3. * KI => self.charge(back),
                59..=66 => self.keep([UP, DOWN][roll as usize % 2], 18),
                _ => self.keep(ahead, 12),
            };
        }
        match roll {
            0..=66 => {
                let list: Vec<usize> = (kit.roots.iter().copied())
                    .filter(|n| kit.commands[*n].state == 1 && kit.commands[*n].buttons & (E | G) == 0)
                    .collect();
                if list.is_empty() {
                    return self.keep(ahead, 8);
                }
                let c = &kit.commands[list[self.roll() as usize % list.len()]];
                let way = [0, ahead, back][usize::from(c.way.min(2))];
                self.keep(0, 2).max(c.buttons | way)
            }
            67..=72 => self.keep(0, 10).max(THROW),
            73..=82 => self.keep(back, 10),
            83..=90 => self.keep([UP, DOWN][roll as usize % 2], 14),
            91..=95 => self.keep(G, 20),
            _ => self.keep(0, 10),
        }
    }
    /// Back twice in the guard, and held.
    fn charge(&mut self, back: u16) -> u16 {
        self.queue = vec![G, G | back];
        (self.hold, self.wait) = (G | back, 40);
        G
    }
}
