//! The fight, 60 ticks a second: made of the disc's motions, with rules of this pak's own.
use crate::moves::{Kit, LEVELS, Level, Motion};
use glam::Vec2;
use kumite_sdk::button::{DOWN, LEFT, RIGHT, UP};
use std::f32::consts::{PI, TAU};

pub const HP: i32 = 100;
pub const GOAL: u8 = 2;
const SECONDS: u32 = 60;
const BODY: f32 = 0.9;
const BLAST: u16 = 3; // both punches
/// The arena's edge, from its middle. The disc's floors are flat and free this far.
pub const ROOM: f32 = 7.;
const FLIGHT: f32 = 0.16;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Stand,
    Walk(usize),
    Guard(usize),
    Strike,
    Blast,
    Block,
    Hurt,
    Fall,
    /// Face up.
    Down(bool),
    Rise,
    Pose,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Swing,
    Hit { heavy: bool },
    Blast,
    Block,
    Slam,
    Fight,
    Over,
}

#[derive(Clone, Copy)]
pub struct Impact {
    pub at: Vec2,
    pub height: f32,
    pub age: u32,
    pub blocked: bool,
    pub heavy: bool,
}

/// Energy on its way to the other fighter.
#[derive(Clone, Copy)]
pub struct Ball {
    pub at: Vec2,
    pub height: f32,
    way: Vec2,
    age: u32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase {
    Intro,
    Ready(u32),
    Fight,
    Over(u32),
}

#[derive(Clone)]
pub struct Player {
    pub act: Act,
    pub motion: Motion,
    pub tick: u32,
    /// Counts the motions, to blend each into the next.
    pub serial: u32,
    pub base: Vec2,
    pub turn: f32,
    pub hp: i32,
    /// Where the health bar was, falling to `hp`.
    pub trail: i32,
    /// Hits taken in a row.
    pub combo: u32,
    struck: bool,
    chain: u32,
    held: u16,
    /// The attack buttons last pressed, what was held then, and how long ago.
    press: Option<(u16, u16, u32)>,
    pub ball: Option<Ball>,
}

/// A place in the space of a fighter's motion, in the arena.
pub fn turned(v: Vec2, turn: f32) -> Vec2 {
    let (s, c) = turn.sin_cos();
    Vec2::new(v.x * c + v.y * s, v.y * c - v.x * s)
}
fn towards(v: Vec2) -> f32 {
    v.x.atan2(v.y)
}
fn around(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

impl Player {
    fn new(at: Vec2, turn: f32, stand: &Motion) -> Self {
        let base = at - turned(stand.root(0), turn);
        Self {
            act: Act::Stand,
            motion: stand.clone(),
            tick: 0,
            serial: 0,
            base,
            turn,
            hp: HP,
            trail: HP,
            combo: 0,
            struck: false,
            chain: 0,
            held: 0,
            press: None,
            ball: None,
        }
    }
    pub fn pos(&self) -> Vec2 {
        self.base + turned(self.motion.root(self.tick), self.turn)
    }
    fn free(&self) -> bool {
        matches!(self.act, Act::Stand | Act::Walk(_) | Act::Guard(_))
    }
    /// Starts a motion where the last one left off.
    fn go(&mut self, act: Act, motion: &Motion, turn: f32) {
        let at = self.pos();
        self.enter(act, motion, at - turned(motion.root(0), turn), turn);
    }
    fn enter(&mut self, act: Act, motion: &Motion, base: Vec2, turn: f32) {
        (self.act, self.motion, self.base, self.turn) = (act, motion.clone(), base, turn);
        self.tick = 0;
        self.struck = false;
        self.serial += 1;
    }
    /// Turns on the spot.
    fn face(&mut self, turn: f32, most: f32) {
        let at = self.pos();
        self.turn += around(turn - self.turn).clamp(-most, most);
        self.base += at - self.pos();
    }
    /// How soon this strike lands, if it still can.
    pub fn threat(&self) -> Option<(Level, u32)> {
        let s = self.motion.strike.filter(|_| self.act == Act::Strike && !self.struck)?;
        (self.tick <= s.tick + 4).then(|| (s.level(), s.tick.saturating_sub(self.tick)))
    }
    fn open(&self) -> bool {
        !matches!(self.act, Act::Fall | Act::Down(_) | Act::Rise | Act::Pose)
    }
}

pub struct Fight {
    pub players: [Player; 2],
    pub kits: [Kit; 2],
    pub wins: [u8; 2],
    pub round: u8,
    pub time: u32,
    pub phase: Phase,
    pub impact: Option<Impact>,
    pub events: Vec<Event>,
    pub practice: bool,
    pub ticks: u32,
    stop: u32,
}

impl Fight {
    pub fn new(kits: [Kit; 2], practice: bool) -> Self {
        let players = [0, 1].map(|i| Player::new(Vec2::ZERO, 0., &kits[i].stand));
        let mut f = Self {
            players,
            kits,
            wins: [0; 2],
            round: 0,
            time: 0,
            phase: Phase::Intro,
            impact: None,
            events: vec![],
            practice,
            ticks: 0,
            stop: 0,
        };
        f.start();
        for (p, kit) in f.players.iter_mut().zip(&f.kits).filter(|_| !practice) {
            p.go(Act::Pose, &kit.pose, p.turn);
        }
        f.phase = if practice { Phase::Fight } else { Phase::Intro };
        f
    }
    fn start(&mut self) {
        self.round += 1;
        self.time = SECONDS * 60;
        for i in 0..2 {
            let side = if i == 0 { -1. } else { 1. };
            let at = Vec2::new(side * 1.5, 0.);
            self.players[i] = Player::new(at, towards(Vec2::new(-side, 0.)), &self.kits[i].stand);
        }
        self.phase = Phase::Ready(0);
    }
    pub fn winner(&self) -> Option<usize> {
        let [a, b] = [0, 1].map(|i| self.players[i].hp);
        (a != b).then_some(usize::from(b > a))
    }
    pub fn finished(&self) -> bool {
        self.wins.iter().any(|w| *w >= GOAL)
    }
    pub fn gap(&self) -> f32 {
        self.players[0].pos().distance(self.players[1].pos())
    }

    pub fn tick(&mut self, pads: [u16; 2]) {
        self.ticks += 1;
        if let Some(hit) = &mut self.impact {
            hit.age += 1;
        }
        self.impact = self.impact.filter(|i| i.age < 16);
        for (p, pad) in self.players.iter_mut().zip(pads) {
            let new = pad & !p.held & 15;
            p.press = if new != 0 {
                Some((new, pad, 0))
            } else {
                p.press.map(|(b, h, n)| (b, h, n + 1)).filter(|x| x.2 < 12)
            };
            p.held = pad;
            p.trail = (p.trail - 1).max(p.hp);
        }
        if self.stop > 0 {
            self.stop -= 1;
            return;
        }
        match self.phase {
            Phase::Intro => {
                if self.players.iter().any(|p| p.press.is_some()) || self.players.iter().all(|p| p.act != Act::Pose) {
                    self.players.iter_mut().for_each(|p| p.press = None);
                    self.round = 0;
                    self.start();
                }
            }
            Phase::Ready(n) => {
                self.phase = if n >= 100 { Phase::Fight } else { Phase::Ready(n + 1) };
                if n == 60 {
                    self.events.push(Event::Fight);
                }
            }
            Phase::Fight => {
                if !self.practice {
                    self.time -= 1;
                }
                for i in 0..2 {
                    self.control(i);
                }
            }
            Phase::Over(n) => {
                self.phase = Phase::Over(n + 1);
                if n == 70
                    && let Some(w) = self.winner()
                    && self.players[w].free()
                {
                    let turn = self.players[w].turn;
                    self.players[w].go(Act::Pose, &self.kits[w].pose, turn);
                }
                if n >= 260 && !self.finished() {
                    self.start();
                }
            }
        }
        self.advance();
        if self.phase == Phase::Fight {
            self.contacts();
            let out = self.players.iter().any(|p| p.hp <= 0);
            if out || self.time == 0 && !self.practice {
                self.phase = Phase::Over(0);
                self.events.push(Event::Over);
                match self.winner() {
                    Some(w) => self.wins[w] += 1,
                    None => self.wins = self.wins.map(|w| w + 1),
                }
                if self.wins == [GOAL; 2] {
                    self.wins = [GOAL - 1; 2]; // both down in the last round: one more
                }
                for (p, kit) in self.players.iter_mut().zip(&self.kits) {
                    if p.free() {
                        p.go(Act::Stand, &kit.stand, p.turn);
                    }
                }
            }
        }
        self.apart();
    }

    fn control(&mut self, i: usize) {
        let (gap, foe) = (self.gap(), &self.players[1 - i]);
        let turn = towards(foe.pos() - self.players[i].pos());
        let threat = foe.threat().is_some() && gap < 2.8 || foe.ball.is_some();
        let (p, kit) = (&mut self.players[i], &self.kits[i]);
        let (ahead, back) = if i == 0 { (RIGHT, LEFT) } else { (LEFT, RIGHT) };
        if p.free() || p.act == Act::Strike && p.tick < 8 {
            p.face(turn, 0.15);
        }
        if p.free() {
            (p.combo, p.chain) = (0, 0);
        }
        if let Some((new, pad, _)) = p.press {
            let way = if pad & DOWN != 0 { 2 } else { usize::from(pad & ahead != 0) };
            if pad & BLAST == BLAST {
                if p.ball.is_none() && (p.free() || p.act == Act::Strike && p.tick < 6) {
                    p.go(Act::Blast, &kit.blast, turn);
                    p.press = None;
                }
            } else {
                let next = p.act == Act::Strike
                    && p.struck
                    && p.chain < 3
                    && p.motion.strike.is_some_and(|s| p.tick >= s.tick + 5);
                if p.free() || next {
                    let button = new.trailing_zeros().min(3) as usize;
                    p.go(Act::Strike, &kit.strikes[button][way], turn);
                    p.chain += 1;
                    p.press = None;
                    self.events.push(Event::Swing);
                }
            }
            return;
        }
        if !p.free() {
            return;
        }
        let pad = p.held;
        // The camera sees the first fighter's right side.
        let side = if i == 0 { [2, 3] } else { [3, 2] };
        let (act, motion) = match pad {
            _ if pad & back != 0 && pad & DOWN != 0 => (Act::Guard(1), &kit.guard[1]),
            _ if pad & back != 0 && threat => (Act::Guard(0), &kit.guard[0]),
            _ if pad & back != 0 => (Act::Walk(1), &kit.walk[1]),
            _ if pad & ahead != 0 && gap > 2.4 => (Act::Walk(4), &kit.walk[4]),
            _ if pad & ahead != 0 && gap > BODY + 0.15 => (Act::Walk(0), &kit.walk[0]),
            _ if pad & UP != 0 => (Act::Walk(side[0]), &kit.walk[side[0]]),
            _ if pad & DOWN != 0 => (Act::Walk(side[1]), &kit.walk[side[1]]),
            _ => (Act::Stand, &kit.stand),
        };
        if act != p.act {
            p.go(act, motion, p.turn);
        }
    }

    /// Moves everyone's motion on a tick, and to the next where it ends.
    fn advance(&mut self) {
        for i in 0..2 {
            let turn = towards(self.players[1 - i].pos() - self.players[i].pos());
            let (p, kit) = (&mut self.players[i], &self.kits[i]);
            p.tick += 1;
            if p.act == Act::Fall && p.tick == p.motion.ticks * 3 / 5 {
                self.events.push(Event::Slam);
            }
            if p.act == Act::Blast && p.tick == p.motion.strike.map_or(10, |s| s.tick) {
                let way = turned(Vec2::Y, p.turn);
                p.ball = Some(Ball { at: p.pos() + way * 0.6, height: kit.tall * 0.8, way, age: 0 });
                self.events.push(Event::Blast);
            }
            p.ball = p.ball.map(|b| Ball { at: b.at + b.way * FLIGHT, age: b.age + 1, ..b }).filter(|b| b.age < 90);
            let end = match p.act {
                Act::Block => 30,
                Act::Hurt if p.motion.ticks < 60 => 40,
                _ => u32::MAX,
            };
            let rise = p.hp > 0 && matches!(p.act, Act::Down(_)) && (p.press.is_some() && p.tick > 14 || p.tick > 45);
            if p.tick < p.motion.ticks.min(end) && !rise {
                continue;
            }
            match p.act {
                Act::Guard(1) => p.tick = p.motion.ticks, // it is a block, held
                Act::Stand | Act::Walk(_) | Act::Guard(_) => {
                    p.base = p.pos() - turned(p.motion.root(0), p.turn);
                    p.tick = 0;
                }
                Act::Fall => {
                    let back = p.motion.clip != kit.fall[2].clip;
                    p.go(Act::Down(back), &kit.down[usize::from(!back)], p.turn);
                }
                Act::Down(back) if rise => {
                    p.go(Act::Rise, &kit.rise[usize::from(!back)], p.turn);
                    p.press = None;
                }
                Act::Down(_) => p.tick = p.tick.min(p.motion.ticks),
                Act::Pose if matches!(self.phase, Phase::Over(_)) => p.tick = p.motion.ticks,
                _ => {
                    let turn = if p.act == Act::Rise { turn } else { p.turn };
                    p.go(Act::Stand, &kit.stand, turn);
                    (p.combo, p.chain) = (0, 0);
                }
            }
        }
    }

    fn contacts(&mut self) {
        let gap = self.gap();
        let at = [0, 1].map(|i| self.players[i].pos());
        let lands = [0, 1].map(|i| {
            let (p, foe) = (&self.players[i], &self.players[1 - i]);
            if !foe.open() {
                return None;
            }
            // Energy flies at the height of the chest, and is guarded high.
            if let Some(b) = p.ball.filter(|b| b.at.distance(at[1 - i]) < 0.45) {
                return Some((Level::Mid, b.height, 7, true));
            }
            let ahead = around(towards(at[1 - i] - at[i]) - p.turn).abs() < 0.8;
            let s = p.motion.strike?;
            let due = p.tick + 2 >= s.tick && p.tick <= s.tick + 4;
            (p.act == Act::Strike && !p.struck && due && ahead && gap <= s.reach + 0.45)
                .then(|| (s.level(), s.height, s.damage(), false))
        });
        for i in 0..2 {
            let Some((level, height, damage, ball)) = lands[i] else { continue };
            if ball {
                self.players[i].ball = None;
            } else {
                self.players[i].struck = true;
            }
            let (turn, back) = (towards(at[1 - i] - at[i]) + PI, if i == 1 { LEFT } else { RIGHT });
            let foe = &mut self.players[1 - i];
            let n = LEVELS.iter().position(|l| *l == level).unwrap_or(0);
            let low = foe.held & DOWN != 0;
            let blocked = (foe.free() || foe.act == Act::Block)
                && foe.held & back != 0
                && (level == Level::Mid || low == (level == Level::Low));
            let heavy = damage >= 12;
            let height = height.clamp(0.3, 2.);
            self.impact = Some(Impact { at: at[1 - i].lerp(at[i], 0.25), height, age: 0, blocked, heavy });
            let kit = &self.kits[1 - i];
            if blocked {
                foe.go(Act::Block, &kit.block[n], turn);
                self.events.push(Event::Block);
                self.stop = 4;
                continue;
            }
            let counter = foe.act == Act::Strike;
            foe.combo += 1;
            let damage = damage * if counter { 13 } else { 10 } * (12 - 2 * foe.combo.min(4) as i32) / 100;
            foe.hp = (foe.hp - damage).max(0);
            if foe.hp == 0 || foe.combo >= 3 {
                foe.go(Act::Fall, &kit.fall[n], turn);
            } else {
                foe.go(Act::Hurt, if heavy { &kit.stagger[n] } else { &kit.hurt[n] }, turn);
            }
            self.events.push(Event::Hit { heavy: heavy || foe.hp == 0 });
            self.stop = if heavy { 8 } else { 5 };
        }
    }

    /// Bodies do not pass through each other, nor out of the arena.
    fn apart(&mut self) {
        let at = [0, 1].map(|i| self.players[i].pos());
        let lying = self.players.iter().any(|p| matches!(p.act, Act::Down(_) | Act::Fall));
        let gap = at[0].distance(at[1]);
        if gap < BODY && !lying {
            let push = (at[1] - at[0]).normalize_or(Vec2::X) * (BODY - gap) / 2.;
            self.players[0].base -= push;
            self.players[1].base += push;
        }
        for p in &mut self.players {
            let at = p.pos();
            p.base += at.clamp_length_max(ROOM) - at;
        }
        if self.practice {
            for p in &mut self.players {
                if p.free() && p.hp < HP {
                    p.hp += 1;
                    p.trail = p.hp;
                }
            }
        }
    }
}
