//! The fight, 60 ticks a second, by the disc's own commands, moves and hits. Up to four fighters in up to four teams.
pub mod guest;

use crate::model::SCALE;
use crate::moves::{Command, E, G, K, Kit, Move, P, Row, id};
use glam::{Vec2, Vec3};
use kumite_sdk::button::{DOWN, LEFT, RIGHT, UP};
use std::{
    f32::consts::{PI, TAU},
    sync::Arc,
};

pub const HP: i32 = 3000;
/// Of one bar of the display.
pub const BAR: i32 = 1000;
pub const KI: f32 = 1000.;
pub const FULL: f32 = 7. * KI;
const SECONDS: u32 = 99;
const BODY: f32 = 0.75;
/// The arena's edge, from its middle. The disc's floors are flat and free this far.
pub const ROOM: f32 = 9.;
/// How high they hover when a fight goes on in the air.
const HOVER: f32 = 2.2;
const GRAVITY: f32 = 0.08 * SCALE;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Free,
    Step,
    /// Ahead or back.
    Dash(bool),
    Guard,
    Block,
    Charge,
    /// A command's move.
    Attack,
    /// On its way after one who was sent flying.
    Chase,
    Hurt,
    /// Thrown up, falling.
    Launched,
    /// Sent far away.
    Blown,
    Down(bool),
    Rise,
    /// Into the next form.
    Change(u8),
    /// Held by an ultimate.
    Held,
    Pose,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// A move's own sound: whose, if it is the voice, and which.
    Cue(usize, bool, u8),
    Hit {
        heavy: bool,
    },
    /// Someone's cry, the stronger the higher: 0 to 2.
    Cry(usize, u8),
    Block,
    Break,
    Slam,
    Vanish,
    Fight,
    Over,
}

impl Event {
    /// The moves' own sounds and voices are the disc's. Which sound a blow makes it does not say: these were picked by
    /// their shape, and the cries by their length. `n` counts the ticks, `voice` gives the folder of a fighter's.
    pub fn sound<'a>(self, n: usize, voice: impl Fn(usize) -> &'a str) -> (String, f32) {
        let voice = |i: usize, k: usize| format!("{}/{k:02}", voice(i));
        match self {
            Self::Cue(_, false, k) => (format!("battle/{k:02}"), 0.9),
            Self::Cue(i, true, k) => (voice(i, k.into()), 0.8),
            Self::Cry(i, strong) => (voice(i, usize::from(strong) * 6 + n % 6), 0.8),
            Self::Vanish => ("sfx/21".into(), 0.8),
            Self::Block => ("sfx/18".into(), 0.9),
            Self::Break => ("sfx/19".into(), 0.9),
            Self::Fight => ("sfx/08".into(), 0.6),
            Self::Over => ("sfx/01".into(), 0.9),
            Self::Hit { heavy: true } => ("sfx/20".into(), 0.9),
            Self::Hit { .. } => (format!("sfx/{:02}", [2, 5, 6][n % 3]), 0.9),
            Self::Slam => ("sfx/23".into(), 0.9),
        }
    }
}

/// A word over the fight, by the one it is about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Call {
    First,
    Counter,
    Crash,
}

#[derive(Clone, Copy)]
pub struct Impact {
    pub at: Vec3,
    pub age: u32,
    pub blocked: bool,
    pub heavy: bool,
}

/// Energy on its way.
#[derive(Clone, Copy)]
pub struct Shot {
    pub owner: usize,
    pub at: Vec3,
    pub way: Vec3,
    pub age: u32,
    /// A beam is drawn from where it began.
    pub from: Vec3,
    pub beam: bool,
    pub size: f32,
    damage: i32,
    spent: bool,
}

impl Shot {
    /// What it does to one in each state, as the disc's hits have it.
    fn rows(&self) -> [Row; 8] {
        [0, 1, 2, 3, 4, 5, 6, 7].map(|k| match (self.beam, k) {
            (_, 5) => (self.damage as u16 / 5, 4, 6, 0., 0.),
            (true, _) => (self.damage as u16, 2, 3, 70., 0.),
            (false, 2 | 4) => (self.damage as u16, 1, 0, 0., 0.7),
            _ => (self.damage as u16, 0, 7, 0., 0.),
        })
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase {
    Intro(u32),
    Ready(u32),
    Fight,
    Over(u32),
}

#[derive(Clone)]
pub struct Player {
    pub act: Act,
    pub id: u16,
    pub frame: f32,
    /// Counts the motions, to blend each into the next.
    pub serial: u32,
    pub pos: Vec2,
    pub y: f32,
    up: f32,
    push: Vec2,
    pub turn: f32,
    pub hp: i32,
    /// Where the health bar was, falling to `hp`.
    pub trail: i32,
    pub ki: f32,
    pub form: usize,
    pub hyper: bool,
    /// 0 to 1000: the blows it took, and the hyper mode.
    pub tired: f32,
    /// Hits taken in a row and their damage.
    pub combo: u32,
    pub hurt: i32,
    /// How long ago the last one was.
    pub since: u32,
    pub team: u8,
    pub foe: usize,
    pub flying: bool,
    /// Of the hit's own, how far its motion carries.
    carry: f32,
    /// How fast its motion goes.
    pace: f32,
    /// The command it is in, and the one before.
    node: Option<usize>,
    from: Option<usize>,
    used: u32,
    fired: bool,
    held: u16,
    /// Buttons pressed together, how long ago the first was, and the pad then.
    press: Option<(u16, u32, u16)>,
    tap: (u16, u32),
    /// A direction was pressed since the last look at it.
    fresh: bool,
    pub call: Option<(Call, u32)>,
}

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
fn on(p: Vec2, y: f32) -> Vec3 {
    Vec3::new(p.x, y, p.y)
}

impl Player {
    fn new(at: Vec2, team: u8, foe: usize) -> Self {
        Self {
            act: Act::Free,
            id: id::STAND,
            frame: 0.,
            serial: 0,
            pos: at,
            y: 0.,
            up: 0.,
            push: Vec2::ZERO,
            turn: towards(-at),
            hp: HP,
            trail: HP,
            ki: 3. * KI,
            form: 0,
            hyper: false,
            tired: 0.,
            combo: 0,
            hurt: 0,
            since: 999,
            team,
            foe,
            flying: false,
            carry: 1.,
            pace: 1.,
            node: None,
            from: None,
            used: 0,
            fired: false,
            held: 0,
            press: None,
            tap: (0, 99),
            fresh: false,
            call: None,
        }
    }
    pub fn free(&self) -> bool {
        matches!(self.act, Act::Free | Act::Dash(_) | Act::Guard | Act::Charge)
    }
    /// What ki comes back to by itself.
    pub fn base(&self) -> f32 {
        let tired = if self.tired > 600. { 2. } else { f32::from(self.tired > 300.) };
        (3. + self.form as f32 - tired) * KI
    }
    /// The ki the next form asks for.
    pub fn next(&self) -> f32 {
        ((4. + self.form as f32) * KI).min(FULL)
    }
    fn enter(&mut self, act: Act, id: u16) {
        // Its own motion in the air, where there is one.
        (self.act, self.id, self.frame) = (act, id, 0.);
        (self.used, self.fired, self.carry, self.pace) = (0, false, 1., 1.);
        self.serial += 1;
        if act != Act::Attack {
            self.node = None;
        }
    }
    fn go(&mut self, kit: &Kit, act: Act, of: u16) {
        let high = of + id::AIR;
        self.enter(act, if self.flying && of < id::AIR && kit.has(high) { high } else { of });
    }
    fn rest(&mut self, kit: &Kit) {
        self.go(kit, Act::Free, id::STAND);
    }
    pub fn chest(&self, kit: &Kit) -> Vec3 {
        on(self.pos, self.y + kit.tall * 0.72)
    }
    /// Where their energy is let go.
    pub fn hands(&self, m: &Move, kit: &Kit) -> Vec3 {
        let ahead = on(turned(Vec2::Y, self.turn), 0.) * 0.35;
        let at = |h: Vec3| on(self.pos + turned(Vec2::new(h.x, h.z), self.turn), self.y + h.y);
        m.hands.map_or_else(|| self.chest(kit) + ahead, at)
    }
    fn open(&self) -> bool {
        !matches!(self.act, Act::Down(_) | Act::Rise | Act::Pose | Act::Held | Act::Change(_))
    }
    /// How soon a strike of this one lands.
    pub fn threat(&self, kit: &Kit) -> Option<f32> {
        if self.act != Act::Attack {
            return None;
        }
        let s = kit.get(self.id).strikes.iter().find(|s| s.to >= self.frame)?;
        Some((s.from - self.frame).max(0.))
    }
    pub fn command<'a>(&self, kit: &'a Kit) -> Option<&'a Command> {
        kit.commands.get(self.node?)
    }
}

/// A blow lands so far over a head too, or under the feet.
const SPARE: f32 = 0.35;

#[derive(Clone)]
pub struct Fight {
    pub players: Vec<Player>,
    pub kits: Vec<Arc<Kit>>,
    pub shots: Vec<Shot>,
    pub time: u32,
    pub phase: Phase,
    pub impacts: Vec<Impact>,
    pub events: Vec<Event>,
    pub practice: bool,
    pub ticks: u32,
    /// The camera looks across this: its right on the screen.
    pub right: Vec2,
    /// The one whose ultimate is being shown, and how long.
    pub ultimate: Option<(usize, usize, u32)>,
    first: bool,
    stop: u32,
}

impl Fight {
    pub fn new(kits: Vec<Arc<Kit>>, teams: &[u8], practice: bool) -> Self {
        let count = kits.len();
        let players = (0..count).map(|i| {
            let far = if count > 2 { 3. } else { 1.6 };
            // The first on the left, the others around.
            let at = Vec2::from_angle(PI + TAU * i as f32 / count as f32) * far;
            Player::new(at, teams[i], 0)
        });
        let mut f = Self {
            players: players.collect(),
            kits,
            shots: vec![],
            time: SECONDS * 60,
            phase: if practice { Phase::Fight } else { Phase::Intro(0) },
            impacts: vec![],
            events: vec![],
            practice,
            ticks: 0,
            right: Vec2::X,
            ultimate: None,
            first: true,
            stop: 0,
        };
        for i in 0..count {
            f.aim(i);
            let (p, kit) = (&mut f.players[i], &f.kits[i]);
            if !practice && kit.has(id::INTRO) {
                p.enter(Act::Pose, id::INTRO);
            }
        }
        f
    }
    /// Turns to the nearest who still stands on another team.
    fn aim(&mut self, i: usize) {
        let me = &self.players[i];
        let near = (0..self.players.len()).filter(|j| self.players[*j].team != me.team && self.players[*j].hp > 0);
        let near = near.min_by(|a, b| {
            let far = |j: usize| self.players[j].pos.distance(me.pos);
            far(*a).total_cmp(&far(*b))
        });
        if let Some(j) = near {
            self.players[i].foe = j;
            self.players[i].turn = towards(self.players[j].pos - self.players[i].pos);
        }
    }
    /// The team that has won, once only one has anyone standing. At time up, the one with the most health left.
    pub fn winner(&self) -> Option<u8> {
        let health = |t: u8| self.players.iter().filter(|p| p.team == t).map(|p| p.hp).sum::<i32>();
        let mut teams: Vec<u8> = self.players.iter().map(|p| p.team).collect();
        teams.sort_unstable();
        teams.dedup();
        let best = teams.iter().copied().max_by_key(|t| health(*t))?;
        let alone = teams.iter().all(|t| *t == best || health(*t) < health(best));
        (alone && health(best) > 0).then_some(best)
    }
    pub fn gap(&self, i: usize) -> f32 {
        let p = &self.players[i];
        p.pos.distance(self.players[p.foe].pos)
    }
    /// The pad's directions that go to this one's foe and away.
    pub fn ways(&self, i: usize) -> (u16, u16) {
        let p = &self.players[i];
        if (self.players[p.foe].pos - p.pos).dot(self.right) >= 0. { (RIGHT, LEFT) } else { (LEFT, RIGHT) }
    }

    pub fn tick(&mut self, pads: &[u16]) {
        self.ticks += 1;
        self.impacts.iter_mut().for_each(|i| i.age += 1);
        self.impacts.retain(|i| i.age < 18);
        for i in 0..self.players.len() {
            self.feel(i, pads.get(i).copied().unwrap_or(0));
        }
        if self.stop > 0 {
            self.stop -= 1;
            return;
        }
        if let Some((by, on, n)) = self.ultimate {
            self.rush(by, on, n);
            return;
        }
        match self.phase {
            Phase::Intro(n) => {
                let skip = n > 20 && self.players.iter().any(|p| p.press.is_some());
                self.phase = Phase::Intro(n + 1);
                if skip || self.players.iter().all(|p| p.act != Act::Pose) {
                    for (p, kit) in self.players.iter_mut().zip(&self.kits) {
                        p.rest(kit);
                    }
                    self.phase = Phase::Ready(0);
                }
            }
            Phase::Ready(n) => {
                self.phase = if n >= 90 { Phase::Fight } else { Phase::Ready(n + 1) };
                if n == 60 {
                    self.events.push(Event::Fight);
                }
            }
            Phase::Fight => {
                if !self.practice {
                    self.time -= 1;
                }
                for i in 0..self.players.len() {
                    self.control(i);
                }
            }
            Phase::Over(n) => {
                self.phase = Phase::Over(n + 1);
                if n == 80 {
                    let win = self.winner();
                    for (p, kit) in self.players.iter_mut().zip(&self.kits) {
                        if Some(p.team) == win && p.free() && !p.flying && kit.has(id::WIN) {
                            p.enter(Act::Pose, id::WIN);
                        }
                    }
                }
            }
        }
        for i in 0..self.players.len() {
            self.advance(i);
        }
        self.fly();
        if self.phase == Phase::Fight {
            self.contacts();
            self.over();
        }
        self.apart();
        self.look();
        self.players.iter_mut().for_each(|p| p.fresh = false);
    }

    /// Takes in one's pad.
    fn feel(&mut self, i: usize, pad: u16) {
        let p = &mut self.players[i];
        let new = pad & !p.held;
        let hit = new & 15;
        // Buttons a few ticks apart count as pressed together.
        p.press = match p.press {
            Some((b, age, _)) if hit != 0 && age < 5 => Some((b | hit, age + 1, pad)),
            _ if hit != 0 => Some((hit, 0, pad)),
            Some((b, age, was)) if age < 14 => Some((b, age + 1, was)),
            _ => None,
        };
        p.tap.1 += 1;
        p.held = pad;
        p.trail = (p.trail - 12).max(p.hp);
        p.since += 1;
        p.call = p.call.map(|c| (c.0, c.1 + 1)).filter(|c| c.1 < 70);
        p.fresh |= new & 0xf0 != 0;
    }

    fn over(&mut self) {
        let mut left: Vec<u8> = self.players.iter().filter(|p| p.hp > 0).map(|p| p.team).collect();
        left.dedup();
        left.sort_unstable();
        left.dedup();
        if left.len() > 1 && (self.time > 0 || self.practice) {
            return;
        }
        self.phase = Phase::Over(0);
        self.events.push(Event::Over);
        for (p, kit) in self.players.iter_mut().zip(&self.kits) {
            if p.free() {
                p.rest(kit);
            }
        }
    }

    /// The camera turns with the first and the one it fights, but never around them when they change places.
    fn look(&mut self) {
        let [a, b] = [&self.players[0], &self.players[self.players[0].foe]];
        if self.players.len() > 2 {
            return;
        }
        let Some(axis) = (b.pos - a.pos).try_normalize() else { return };
        let axis = if axis.dot(self.right) < 0. { -axis } else { axis };
        self.right = self.right.lerp(axis, 0.06).normalize_or(axis);
    }

    /// Starts a command's move.
    fn start(&mut self, i: usize, n: usize, from: Option<usize>) -> bool {
        let (p, kit) = (&mut self.players[i], &self.kits[i]);
        let c = &kit.commands[n];
        let cost = Self::cost(c);
        if p.ki < cost || c.is(Command::ULTIMATE) && !p.hyper || c.is(Command::HYPER) && (p.hyper || p.ki < 3. * KI) {
            return false;
        }
        if c.is(Command::TRANSFORM) && (p.form + 1 >= kit.forms || p.ki < p.next()) {
            return false;
        }
        p.ki -= cost;
        let of = if p.flying && kit.has(c.air) { c.air } else { c.ground };
        p.enter(Act::Attack, of);
        (p.node, p.from) = (Some(n), from);
        if c.is(Command::TRANSFORM) {
            p.act = Act::Change(0);
        } else if c.is(Command::HYPER) {
            p.hyper = true;
        }
        true
    }
    pub fn cost(c: &Command) -> f32 {
        if c.is(Command::ULTIMATE) {
            0.
        } else if c.is(Command::DEATH) && c.state != 0 {
            2. * KI
        } else {
            c.cost
        }
    }

    /// The command these buttons are, among the first ones or those that follow a move.
    fn find(&self, i: usize, list: &[usize], buttons: u16, way: u16) -> Option<usize> {
        let (p, kit) = (&self.players[i], &self.kits[i]);
        let ok = |c: &Command| match c.state {
            0 => true,
            0x40 => matches!(p.act, Act::Dash(true)),
            0x4003 => false,
            _ if c.state & 0x8000 != 0 => p.hyper,
            _ => true,
        };
        let fits = |n: &&usize| {
            let c = &kit.commands[**n];
            c.buttons == buttons && (c.way == way || c.way == 0) && ok(c)
        };
        // One for this very direction, and for a dash, goes first. Hyper mode's own replace the common ones.
        let mut all: Vec<usize> = list.iter().filter(fits).copied().collect();
        all.sort_by_key(|n| {
            let c = &kit.commands[*n];
            // (a skill on the buttons of a throw or of plain blows does not hide those)
            let hides = c.is(Command::RARE) || c.buttons == THROW && c.flags != 0;
            (hides, c.state != 0x40, c.state & 0x8000 == 0, c.way != way)
        });
        // Two with the same buttons are two of the disc's skills: up asks for the second.
        let twin = all.get(1).filter(|n| {
            let (a, b) = (&kit.commands[all[0]], &kit.commands[**n]);
            p.held & UP != 0 && (a.way, a.state, a.buttons) == (b.way, b.state, b.buttons)
        });
        twin.or(all.first()).copied()
    }

    fn control(&mut self, i: usize) {
        let kit = self.kits[i].clone();
        let (ahead, back) = self.ways(i);
        let gap = self.gap(i);
        let foe = &self.players[self.players[i].foe];
        let turn = towards(foe.pos - self.players[i].pos);
        let blown = matches!(foe.act, Act::Blown | Act::Launched) && foe.hp > 0;
        let p = &mut self.players[i];
        if p.hp <= 0 {
            return;
        }
        let fresh = p.fresh;
        if p.free() || p.act == Act::Attack && p.frame < 6. {
            p.turn += around(turn - p.turn).clamp(-0.18, 0.18);
        }
        if p.free() {
            p.combo = if p.since > 30 { 0 } else { p.combo };
        }

        if let Some((mut buttons, age, pad)) = p.press {
            let way = if pad & ahead != 0 { 1 } else { u16::from(pad & back != 0) * 2 };
            // A held guard is part of what is pressed with it.
            if p.held & G != 0 && buttons != E {
                buttons |= G;
            }
            // Another button soon after the first makes it another move.
            if p.act == Act::Attack && p.frame < 5. && buttons.count_ones() > 1 && age > 0 {
                let node = p.node.map_or(0, |n| kit.commands[n].buttons);
                let from = p.from;
                if node & buttons == node && node != buttons {
                    let list = from.map_or(&kit.roots, |n| &kit.commands[n].next);
                    if let Some(n) = self.find(i, list, buttons, way)
                        && self.start(i, n, from)
                    {
                        return;
                    }
                }
                return;
            }
            // The next of a series.
            if p.act == Act::Attack
                && let Some(node) = p.node
            {
                let frame = p.frame;
                let (cancel, id) = (kit.get(p.id).cancel, p.id);
                if let Some(n) = self.find(i, &kit.commands[node].next, buttons, way) {
                    let c = &kit.commands[n];
                    if frame >= c.from && frame <= c.to + 4. && self.start(i, n, Some(node)) {
                        self.players[i].press = None;
                        return;
                    }
                    if frame < c.from {
                        return;
                    }
                }
                if frame < cancel || id != self.players[i].id {
                    return;
                }
            }
            let p = &mut self.players[i];
            let ready = p.free() || p.act == Act::Step && p.frame > 8. || p.act == Act::Attack;
            if ready {
                if buttons == E && blown && gap > 1.2 && p.ki >= 0.5 * KI {
                    p.ki -= 0.5 * KI;
                    p.go(&kit, Act::Chase, id::DASH);
                    p.press = None;
                    return;
                }
                if buttons != G
                    && let Some(n) = self.find(i, &kit.roots, buttons, way)
                {
                    if self.start(i, n, None) {
                        // A pair may still become three.
                        if age > 4 {
                            self.players[i].press = None;
                        }
                        return;
                    }
                    self.players[i].press = None;
                }
            }
        }
        self.walk(i, fresh, (ahead, back), gap);
    }

    /// Guard, steps, dashes and walking.
    fn walk(&mut self, i: usize, fresh: bool, (ahead, back): (u16, u16), gap: f32) {
        let kit = &self.kits[i];
        let p = &mut self.players[i];
        let pad = p.held;
        let way = pad & 0xf0;
        let mut twice = 0;
        if fresh {
            if way == p.tap.0 && p.tap.1 < 14 {
                twice = way;
            }
            p.tap = (way, 0);
        }
        let done = p.act == Act::Attack && p.frame >= kit.get(p.id).cancel && way != 0;
        if !p.free() && !done {
            return;
        }
        if pad & G != 0 {
            if twice & back != 0 || p.act == Act::Charge && pad & back != 0 {
                if p.act != Act::Charge {
                    p.go(kit, Act::Charge, id::CHARGE);
                }
            } else if twice & DOWN != 0 && !p.flying && kit.has(id::TAUNT) {
                p.enter(Act::Attack, id::TAUNT);
            } else if fresh && way == UP {
                p.go(kit, Act::Step, id::LEFT);
            } else if fresh && way == DOWN {
                p.go(kit, Act::Step, id::RIGHT);
            } else if p.act != Act::Guard {
                p.go(kit, Act::Guard, id::GUARD);
            }
            return;
        }
        if twice != 0 {
            let of = match twice {
                t if t & ahead != 0 => id::STEP,
                t if t & back != 0 => id::HOP,
                UP => id::LEFT,
                _ => id::RIGHT,
            };
            p.go(kit, Act::Step, of);
            p.tap.1 = 99;
            return;
        }
        if let Act::Dash(on) = p.act
            && way & if on { ahead } else { back } != 0
            && (!on || gap > 1.)
        {
            return;
        }
        let of = match way {
            w if w & ahead != 0 => id::WALK,
            w if w & back != 0 => id::BACK,
            UP => id::ASIDE,
            DOWN => id::ASIDE + 1,
            _ => id::STAND,
        };
        if p.act != Act::Free || p.id % id::AIR != of {
            p.go(kit, Act::Free, of);
        }
    }

    /// Moves one's motion on, and to the next where it ends.
    fn advance(&mut self, i: usize) {
        let kit = self.kits[i].clone();
        let foe = self.players[self.players[i].foe].clone();
        let (ahead, back) = self.ways(i);
        let p = &mut self.players[i];
        let gap = p.pos.distance(foe.pos);
        let turn = towards(foe.pos - p.pos);
        let ahead_of = turned(Vec2::Y, p.turn);
        let m: &Move = kit.get(p.id);

        // Ki comes back to its level, tiredness goes.
        let base = p.base();
        p.ki = if p.hyper {
            p.ki - 9.
        } else if p.act == Act::Charge {
            p.ki + 28.
        } else if p.ki < base {
            (p.ki + 4.).min(base)
        } else {
            (p.ki - 1.).max(base)
        }
        .clamp(0., FULL);
        if p.hyper && p.ki <= 0. && self.ultimate.is_none() {
            (p.hyper, p.tired) = (false, (p.tired + 400.).min(1000.));
        }
        p.tired = (p.tired - if p.hyper { 0. } else { 0.35 }).max(0.);

        let before = p.frame;
        p.frame += m.speed(p.frame) * p.pace;
        let lying = matches!(p.act, Act::Down(_) | Act::Launched | Act::Blown | Act::Held);
        if !lying && p.act != Act::Chase {
            let step = turned(m.root(p.frame.min(m.ticks)) - m.root(before), p.turn);
            p.pos += step * p.carry;
            let slide = m.slide(before);
            if slide <= 0. || gap > BODY + 0.1 {
                p.pos += ahead_of * slide;
            }
        }
        self.events.extend(cues(i, m, before, p.frame));
        let speed = |p: &Player| if p.flying { 1.3 } else { 1. };
        match p.act {
            // The disc's walks stay on the spot, the game moves them.
            Act::Free if p.id % id::AIR == id::WALK && gap > BODY + 0.1 => p.pos += ahead_of * 0.032 * speed(p),
            Act::Free if p.id % id::AIR == id::BACK => p.pos -= ahead_of * 0.028 * speed(p),
            Act::Free if [id::ASIDE, id::ASIDE + 1].contains(&(p.id % id::AIR)) => {
                let side = if (p.id % id::AIR == id::ASIDE) == (ahead == RIGHT) { -1. } else { 1. };
                p.pos += turned(Vec2::X * side, p.turn) * 0.026;
            }
            Act::Step if p.frame < 14. && [id::STEP, id::HOP].contains(&(p.id % id::AIR)) => {
                let on = p.id % id::AIR == id::STEP;
                let v = 0.13 * (1. - p.frame / 16.);
                if !on || gap > BODY + 0.1 {
                    p.pos += ahead_of * if on { v } else { -v };
                }
            }
            Act::Step if p.frame < 14. && [id::LEFT, id::RIGHT].contains(&(p.id % id::AIR)) => {
                let side = if (p.id % id::AIR == id::LEFT) == (ahead == RIGHT) { -1. } else { 1. };
                p.pos += turned(Vec2::X * side, p.turn) * 0.09;
            }
            Act::Dash(on) => p.pos += ahead_of * if on { 0.17 } else { -0.13 },
            Act::Chase => {
                let to = on(foe.pos, foe.y) - on(p.pos, p.y);
                let step = to.clamp_length_max(0.42);
                p.pos += Vec2::new(step.x, step.z);
                p.y += step.y;
                (p.turn, p.flying) = (turn, true);
                if gap < BODY + 0.35 || p.frame > 70. {
                    // They fight on in the air.
                    p.y = p.y.max(HOVER * 0.7);
                    p.rest(&kit);
                    p.serial += 1;
                }
                return;
            }
            _ => {}
        }
        // High up, or back to the ground with the other.
        if p.flying && p.free() {
            let to = if foe.flying || foe.y > 0.5 || p.since < 60 { HOVER } else { 0. };
            p.y += (to - p.y).clamp(-0.05, 0.05);
            if p.y <= 0.02 && to == 0. {
                (p.flying, p.y) = (false, 0.);
                p.rest(&kit);
            }
        }

        if p.act == Act::Attack
            && !p.fired
            && p.frame >= m.fire
            && let Some(c) = p.command(&kit)
        {
            p.fired = true;
            let beam = c.is(Command::DEATH) && m.strikes.is_empty();
            if beam || c.is(Command::BLAST) {
                let at = p.hands(m, &kit) + on(ahead_of, 0.) * 0.2;
                let to = foe.chest(&self.kits[p.foe]);
                let way = (to - at).normalize_or(on(ahead_of, 0.)) * if beam { 0.34 } else { 0.24 };
                let damage = if beam { 650 + 40 * i32::from(c.is(0x2000)) } else { 70 };
                let size = if beam { 0.5 } else { 0.2 };
                self.shots.push(Shot { owner: i, at, way, age: 0, from: at, beam, size, damage, spent: false });
            }
        }
        self.falls(i, &kit);
        let p = &mut self.players[i];
        let end = match p.act {
            Act::Attack | Act::Step => m.end,
            Act::Hurt | Act::Block => m.end.min(44.),
            _ => m.ticks,
        };
        if matches!(p.act, Act::Down(_)) && p.hp > 0 && (p.press.is_some() && p.frame > 12. || p.frame > 50.) {
            let prone = p.act == Act::Down(true);
            p.go(&kit, Act::Rise, if prone { id::PRONE_RISE } else { id::RISE });
            p.press = None;
            return;
        }
        if p.frame < end || matches!(p.act, Act::Launched | Act::Blown | Act::Held) {
            p.frame = p.frame.min(m.ticks);
            return;
        }
        match p.act {
            // Time goes on for one who lies, until they get up.
            Act::Down(_) => {}
            Act::Guard => p.frame = m.ticks,
            Act::Free | Act::Dash(_) | Act::Charge => p.frame -= m.ticks,
            Act::Step if p.held & ahead != 0 && p.id % id::AIR == id::STEP => p.go(&kit, Act::Dash(true), id::DASH),
            Act::Step if p.held & back != 0 && p.id % id::AIR == id::HOP => p.go(&kit, Act::Dash(false), id::DASH_BACK),
            Act::Pose if matches!(self.phase, Phase::Over(_)) => p.frame = m.ticks,
            Act::Change(2) => p.rest(&kit),
            Act::Change(n) => {
                if n == 0 {
                    p.form += 1;
                    p.hp = (p.hp + 100).min(HP);
                }
                p.enter(Act::Change(n + 1), id::POWER + 8 * (u16::from(n) + 1));
            }
            // A series of blows goes on by itself once it landed.
            Act::Attack
                if p.used != 0
                    && p.command(&kit).is_some_and(|c| {
                        c.skill != 0 && !c.next.is_empty() && kit.commands[c.next[0]].skill == c.skill
                    }) =>
            {
                let from = p.node;
                let next = from.map(|n| kit.commands[n].next[0]);
                if let Some(n) = next {
                    self.start(i, n, from);
                }
            }
            _ => {
                if p.act == Act::Rise {
                    p.turn = turn;
                }
                p.combo = 0;
                p.rest(&kit);
            }
        }
    }

    /// One in the air without wings.
    fn falls(&mut self, i: usize, kit: &Kit) {
        let p = &mut self.players[i];
        match p.act {
            Act::Launched => {
                p.pos += p.push;
                p.up = (p.up - GRAVITY).max(-2.5 * SCALE);
                p.y += p.up;
            }
            Act::Blown => {
                p.pos += p.push;
                p.push *= 0.975;
                p.y = (p.y + p.up).max(0.);
                p.up -= GRAVITY * 0.35;
                if p.held & G != 0 && p.frame > 22. && p.hp > 0 {
                    // It catches itself.
                    p.flying = p.y > 1.;
                    p.y = if p.flying { p.y } else { 0. };
                    p.rest(kit);
                    return;
                }
                if p.y > 0. && p.frame < 70. {
                    return;
                }
            }
            _ => {
                if !p.flying && p.act != Act::Held && p.y > 0. {
                    p.y = (p.y - 0.12).max(0.);
                }
                return;
            }
        }
        if p.y <= 0. {
            let prone = p.id % id::AIR == 128;
            p.flying = false;
            p.y = 0.;
            p.enter(Act::Down(prone), if prone { id::PRONE } else { id::LIE });
            self.events.push(Event::Slam);
        }
    }

    fn fly(&mut self) {
        let mut lands = vec![];
        for (n, s) in self.shots.iter_mut().enumerate() {
            s.age += 1;
            s.at += s.way;
            for (j, p) in self.players.iter().enumerate() {
                let near = s.at.distance(p.chest(&self.kits[j]));
                if !s.spent && j != s.owner && p.team != self.players[s.owner].team && p.open() && near < s.size + 0.38
                {
                    lands.push((n, j));
                    s.spent = true;
                }
            }
        }
        for (n, j) in lands {
            let s = self.shots[n];
            let rows = s.rows();
            self.hit(s.owner, j, &rows, 0, s.at, s.way);
        }
        let far = ROOM * 2.;
        self.shots.retain(|s| !(s.spent && !s.beam) && s.age < 110 && s.at.distance(s.from) < far && s.at.y > -0.5);
        // What is left of a beam that landed goes out.
        for s in self.shots.iter_mut().filter(|s| s.spent) {
            s.way *= 0.5;
            s.from = s.from.lerp(s.at, 0.12);
            s.size *= 0.93;
        }
        self.shots.retain(|s| s.size > 0.08);
    }

    fn contacts(&mut self) {
        let mut lands = vec![];
        for (i, p) in self.players.iter().enumerate() {
            if !matches!(p.act, Act::Attack | Act::Change(_)) || p.hp <= 0 {
                continue;
            }
            let m = self.kits[i].get(p.id);
            for (n, s) in m.strikes.iter().enumerate().take(30) {
                if p.used & 1 << n != 0 || !m.out(s, p.frame) {
                    continue;
                }
                let k = ((p.frame - s.from) as usize).min(s.path.len().saturating_sub(1));
                let reach = s.path.get(k).copied().unwrap_or_default();
                let at = p.pos + turned(Vec2::new(reach.x, reach.z), p.turn);
                for (j, foe) in self.players.iter().enumerate() {
                    if j == i || foe.team == p.team || !foe.open() && !(foe.act == Act::Down(false) && s.flags == 0x20)
                    {
                        continue;
                    }
                    let tall = self.kits[j].tall;
                    let flat = at.distance(foe.pos) < s.size + 0.34
                        || foe.pos.distance(p.pos) < BODY + 0.1
                            && around(towards(foe.pos - p.pos) - p.turn).abs() < 0.9;
                    let y = p.y + reach.y;
                    if flat && y > foe.y - s.size - SPARE && (y < foe.y + tall + s.size + SPARE || s.seizes()) {
                        let at = on(at.lerp(foe.pos, 0.4), y.clamp(foe.y + 0.25, foe.y + tall));
                        lands.push((i, j, n, s.hit, s.flags, at));
                    }
                }
            }
        }
        for (i, j, n, hit, flags, at) in lands {
            self.players[i].used |= 1 << n;
            let rows = self.kits[i].hits[hit];
            let way = on(turned(Vec2::Y, self.players[i].turn), 0.);
            self.hit(i, j, &rows, flags, at, way);
        }
    }

    fn hit(&mut self, i: usize, j: usize, rows: &[Row; 8], flags: u16, at: Vec3, way: Vec3) {
        let kit = self.kits[j].clone();
        let (ahead, _) = self.ways(j);
        let from = self.players[i].clone();
        let foe = &mut self.players[j];
        let turn = towards(-Vec2::new(way.x, way.z));
        let behind = around(turn - foe.turn).abs() > 1.9;
        let guards = matches!(foe.act, Act::Guard | Act::Block) && !behind && foe.held & G != 0;
        // Ahead at the last moment, from a guard: it is gone, and behind the other.
        if guards && foe.held & ahead != 0 && foe.tap.1 < 12 && foe.ki >= KI {
            foe.ki -= KI;
            foe.pos = from.pos - turned(Vec2::Y, from.turn) * (BODY + 0.25);
            foe.turn = from.turn;
            foe.rest(&kit);
            foe.press = None;
            self.events.push(Event::Vanish);
            return;
        }
        let kind = match foe.act {
            _ if guards && flags & 0x20 == 0 => 5,
            Act::Launched => 2,
            Act::Blown => 4,
            Act::Attack => 1,
            _ if behind => 3,
            Act::Hurt => 7,
            _ => 0,
        };
        let row = rows[kind];
        let (raw, effect, x, f1, f2) = row;
        let blocked = kind == 5 && effect == 4;
        if raw == 0 && effect == 0 && x == 0 {
            return;
        }
        let heavy = matches!(effect, 1 | 2) || raw >= 60;
        self.impacts.push(Impact { at, age: 0, blocked, heavy });
        self.stop = match () {
            _ if self.players.len() > 2 => 0,
            _ if blocked => 3,
            _ if heavy => 7,
            _ => 4,
        };
        let foe = &mut self.players[j];
        if blocked {
            let chip = if raw > 0 { i32::from(raw) } else { i32::from(rows[0].0) / 10 };
            foe.hp = (foe.hp - chip).max(1);
            foe.ki = (foe.ki - 20.).max(0.);
            foe.since = foe.since.clamp(60, 80);
            foe.go(&kit, Act::Block, 112 + x.clamp(0, 11) as u16);
            self.events.push(Event::Block);
            return;
        }
        // An ultimate takes hold.
        if effect == 3
            && from.act == Act::Attack
            && from.command(&self.kits[i]).is_some_and(|c| c.is(Command::ULTIMATE))
        {
            foe.enter(Act::Held, id::HURT + 7);
            foe.combo = 0;
            foe.hurt = 0;
            self.ultimate = Some((i, j, 0));
            return;
        }
        foe.combo = if foe.since < 60 { foe.combo + 1 } else { 1 };
        if foe.combo == 1 {
            foe.hurt = 0;
        }
        let damage = takes(&from, foe, foe.combo, kind, &row);
        foe.hp = (foe.hp - damage).max(0);
        foe.hurt += damage;
        foe.since = 0;
        foe.tired = (foe.tired + 0.1 * damage as f32).min(1000.);
        foe.ki = (foe.ki + 25.).min(FULL);
        if foe.ki < foe.form as f32 * KI * 0.5 && foe.form > 0 {
            foe.form -= 1; // the form cannot be held without ki
        }
        self.players[i].ki = (from.ki + if from.hyper { 0. } else { 45. }).min(FULL);
        if self.first {
            self.first = false;
            self.players[i].call = Some((Call::First, 0));
        } else if kind == 1 {
            self.players[i].call = Some((Call::Counter, 0));
        } else if kind == 5 || guards {
            self.players[i].call = Some((Call::Crash, 0));
            self.events.push(Event::Break);
        }
        self.events.push(Event::Hit { heavy });
        let far = self.players[j].hp == 0 || matches!(effect, 1 | 2);
        self.events.push(Event::Cry(j, if far { 2 } else { u8::from(heavy) }));
        let foe = &mut self.players[j];
        let away = Vec2::new(way.x, way.z).normalize_or(Vec2::X);
        foe.turn = if behind { turn + PI } else { turn };
        let dead = foe.hp == 0;
        match effect {
            0 if !dead => {
                let high = foe.flying && kit.has(id::HURT + x as u16 + id::AIR);
                foe.enter(Act::Hurt, id::HURT + x.max(0) as u16 + if high { id::AIR } else { 0 });
                foe.carry = if f1 == 0. { 1. } else { f1.abs().min(2.) } * 0.85;
            }
            2 | 3 => {
                foe.enter(Act::Blown, id::BLOWN);
                let (push, up) = flight(effect, f1, f2);
                (foe.push, foe.up) = (away * push, up);
            }
            _ => {
                const FALLS: [u16; 6] = [138, 128, 139, 129, 130, 130];
                foe.enter(Act::Launched, FALLS[x.clamp(0, 5) as usize]);
                let (push, up) = flight(effect, f1, f2);
                (foe.push, foe.up) = (away * push, up);
                foe.flying = false;
            }
        }
        if effect == 2 || effect == 3 {
            foe.flying = false;
        }
    }

    /// The ultimate: a rush of blows nobody can stop, and the last one.
    fn rush(&mut self, i: usize, j: usize, n: u32) {
        const LONG: u32 = 170;
        self.ultimate = (n < LONG).then_some((i, j, n + 1));
        let kits = [self.kits[i].clone(), self.kits[j].clone()];
        let way = turned(Vec2::Y, self.players[i].turn);
        let at = self.players[i].pos + way * (BODY + 0.05);
        let turn = self.players[i].turn + PI;
        let foe = &mut self.players[j];
        (foe.pos, foe.turn) = (foe.pos.lerp(at, 0.3), turn);
        let list: Vec<usize> = kits[0].roots.iter().copied().filter(|n| kits[0].commands[*n].buttons <= 2).collect();
        if n.is_multiple_of(20) && n + 30 < LONG {
            let of = kits[0].commands[list[(n / 20) as usize % list.len().max(1)]].ground;
            self.players[i].enter(Act::Attack, of);
        }
        let foe = &mut self.players[j];
        if n % 20 == 10 && n + 30 < LONG {
            foe.enter(Act::Held, id::HURT + 7 + (n / 20 % 5) as u16);
            foe.hp = (foe.hp - 110).max(1);
            (foe.combo, foe.since) = (foe.combo + 1, 0);
            foe.hurt += 110;
            self.impacts.push(Impact { at: foe.chest(&kits[1]), age: 0, blocked: false, heavy: n % 40 == 10 });
            self.events.push(Event::Hit { heavy: n % 40 == 10 });
            self.events.push(Event::Cry(j, u8::from(n % 40 == 10)));
        }
        for (k, kit) in [i, j].into_iter().zip(&kits) {
            let p = &mut self.players[k];
            let m = kit.get(p.id);
            p.frame = (p.frame + 1.).min(m.ticks);
        }
        if n == LONG {
            let foe = &mut self.players[j];
            foe.act = Act::Hurt;
            (self.players[i].hyper, self.players[i].ki) = (false, KI);
            let rows = [(420, 2, 3, 70., 0.); 8];
            let at = self.players[j].chest(&kits[1]);
            self.hit(i, j, &rows, 0x20, at, on(way, 0.));
            self.players[i].rest(&kits[0]);
        }
        for p in &mut self.players {
            p.press = None;
        }
    }

    /// Bodies do not pass through each other, nor out of the arena.
    fn apart(&mut self) {
        for i in 0..self.players.len() {
            for j in 0..i {
                let [a, b] = [&self.players[i], &self.players[j]];
                let lying =
                    [a, b].iter().any(|p| matches!(p.act, Act::Down(_) | Act::Launched | Act::Blown | Act::Chase));
                let gap = a.pos.distance(b.pos);
                if gap < BODY && !lying && (a.y - b.y).abs() < 1.2 && a.hp > 0 && b.hp > 0 {
                    let push = (a.pos - b.pos).normalize_or(Vec2::X) * (BODY - gap) / 2.;
                    self.players[i].pos += push;
                    self.players[j].pos -= push;
                }
            }
        }
        for p in &mut self.players {
            p.pos = p.pos.clamp_length_max(ROOM);
        }
        if self.practice {
            for p in self.players.iter_mut().filter(|p| p.since > 90) {
                p.hp = (p.hp + 30).min(HP);
                p.trail = p.trail.max(p.hp);
            }
        }
        if self.players.len() > 2 {
            for i in 0..self.players.len() {
                let gone = self.players[self.players[i].foe].hp <= 0;
                let p = &self.players[i];
                if p.free() && (gone || p.act == Act::Free && self.ticks.is_multiple_of(40)) {
                    let turn = p.turn;
                    self.aim(i);
                    self.players[i].turn = turn;
                }
            }
        }
    }
}
/// The health a blow takes that is the `combo`th in a row. `kind`: whom it meets, as in [`Row`]s.
fn takes(from: &Player, foe: &Player, combo: u32, kind: usize, &(raw, effect, ..): &Row) -> i32 {
    let raw = if effect == 3 { 260. } else { f32::from(raw) };
    let level = 100. + 8. * (from.form as f32 - foe.form as f32) + if from.hyper { 20. } else { 0. };
    let falls = 1f32.max(100. - 3. * (combo as f32 - 1.)) / 100.;
    let counter = if kind == 1 { 1.25 } else { 1. } * if foe.hyper { 1.5 } else { 1. };
    ((raw * level / 100. * falls * counter) as i32).max(1)
}
/// How fast a blow sends one away, and up.
fn flight(effect: u16, f1: f32, f2: f32) -> (f32, f32) {
    if matches!(effect, 2 | 3) {
        let v = match f1 {
            _ if effect == 3 => 45.,
            0. => 60.,
            f => f,
        };
        return (v.min(80.) * SCALE * 0.034, 0.055);
    }
    let (up, on) = if effect == 1 { (f2, f1) } else { (0.8, 0.4) };
    (if on == 0. { 0.3 } else { on } * 0.85 * SCALE, if up == 0. { 1.5 } else { up } * 0.95 * SCALE)
}
/// The sounds of a move between two of its frames.
fn cues(i: usize, m: &Move, before: f32, now: f32) -> impl Iterator<Item = Event> + '_ {
    let due = move |at: f32| (before < at || before == 0. && at == 0.) && now >= at && now > before;
    m.cues.iter().filter(move |c| due(c.0)).map(move |c| Event::Cue(i, c.1, c.2))
}

/// The buttons of a throw, for the computer and the help.
pub const THROW: u16 = P | G;
pub const FORM: u16 = P | K | G;
pub const ALL: u16 = P | K | G | E;
