//! A fighter of this game in a match with those of others. The one they face is known here only by what a `View` says
//! of them, which the second fighter of the fight stands for: built as the guest is, and on their team, so that nothing
//! of these rules strikes them by itself.
use super::*;
use crate::{
    Index,
    cpu::Cpu,
    model::Model,
    view::{self, Last},
};
use anyhow::{Context, Result, ensure};
use glam::{Mat4, Quat};
use ok_pak_common::{
    input::Pad,
    rig::{Joint, Rig},
    versus::{Attack, Contact, Grab, Impulse, Level, Phase as Stage, Sweep, View},
};
use std::sync::Mutex;

/// What the bar of a fighter is full of.
pub const LIFE: i32 = HP;
/// How long a throw holds before the two clash, and the frame of that they are hurled apart at, in ticks.
const CATCH: u32 = 14;
const APART: f32 = 14.;
/// The clash goes by so fast in its own scene that nobody would see who does what.
const SLOW: f32 = 0.5;
/// The motions a blow of another game is taken with: high, in the middle and low, light and heavy.
const TAKEN: [[u16; 2]; 3] = [[7, 10], [8, 11], [24, 18]];
/// The same for a guard.
const GUARDED: [u16; 3] = [112, 113, 115];
/// How long one lies hurt at the most, as the game itself has it.
const SHAKEN: f32 = 44.;

/// A file of the pack to hear, and how loud.
pub type Call = (String, f32);

struct Data {
    /// A clip is read as it is first used.
    models: Mutex<Vec<Model>>,
    /// Of each form.
    rigs: Vec<Rig>,
    heads: Vec<Vec<usize>>,
    voice: String,
    /// What brings the clash, which is high up in its scene, down to where they stand.
    down: f32,
    /// A plain blow, which stands for any the other strikes.
    blow: u16,
}

#[derive(Clone, Copy, PartialEq)]
enum Throw {
    /// So many ticks ago.
    Caught(u32),
    /// Both move about one place.
    Clash,
    Sent,
}

#[derive(Clone)]
pub struct Guest {
    data: Arc<Data>,
    fight: Fight,
    health: i32,
    floor: f32,
    cpu: Option<Cpu>,
    seed: u32,
    /// The other one is on their way through the air after a blow of the guest's, or how long they are stunned.
    sent: Option<Act>,
    stunned: u32,
    /// The other strikes low: a guard here is one for every height.
    low: bool,
    /// How high the other's head is.
    top: f32,
    throw: Option<Throw>,
    /// Who was in the hands had so much, of this game's points at the start; none: nobody is.
    pair: Option<(i32, i32)>,
    last: [Last; 2],
    /// The same as [`Last::shown`], in metres and with the head turned to the other.
    shown: [Vec<Mat4>; 2],
    gaze: Vec2,
    calls: Vec<Call>,
}

/// What is out: a strike of the move, or a shot, by their numbers.
#[derive(Clone, Copy)]
enum Out {
    Limb(usize),
    Shot(usize),
}

const JOINTS: [(Joint, &str); 18] = [
    (Joint::Hips, "WAIST"),
    (Joint::Waist, "STMC"),
    (Joint::Chest, "CHEST"),
    (Joint::Head, "HEAD"),
    (Joint::ArmL, "RARM1"),
    (Joint::ElbowL, "RARM2"),
    (Joint::HandL, "RHANDROT"),
    (Joint::ArmR, "LARM1"),
    (Joint::ElbowR, "LARM2"),
    (Joint::HandR, "LHANDROT"),
    (Joint::ThighL, "RLEG1"),
    (Joint::KneeL, "RLEG2"),
    (Joint::FootL, "RFOOT1"),
    (Joint::ThighR, "LLEG1"),
    (Joint::KneeR, "LLEG2"),
    (Joint::FootR, "LFOOT1"),
    (Joint::ToeL, "RFOOT2"),
    (Joint::ToeR, "LFOOT2"),
];

fn flat_of(v: Vec3) -> Vec2 {
    Vec2::new(v.x, v.z)
}
fn ahead(turn: f32) -> Vec2 {
    turned(Vec2::Y, turn)
}
/// Bones in metres, without the disc's size.
fn metres(world: &[Mat4]) -> Vec<Mat4> {
    world.iter().map(|m| *m * Mat4::from_scale(Vec3::splat(1. / SCALE))).collect()
}
/// Upright, as the model has it, on the floor.
fn rig(m: &mut Model) -> Result<Rig> {
    let bind = metres(&m.world(Mat4::from_scale(Vec3::splat(SCALE)), &[])?);
    let mut kind = vec![None; bind.len()];
    for (joint, name) in JOINTS {
        if let Some(n) = m.node(name) {
            kind[n] = Some(joint);
        }
    }
    let low = ["LFOOT1", "LFOOT2"].iter().filter_map(|n| m.node(n)).map(|n| bind[n].w_axis.y).fold(f32::MAX, f32::min);
    let up = Mat4::from_translation(Vec3::Y * -low);
    Ok(Rig::new(bind.into_iter().map(|m| up * m).collect(), m.parents(), kind, 1., None))
}

impl Guest {
    /// `read` gives a file of the pack.
    pub fn load(index: &Index, id: usize, costume: usize, read: &dyn Fn(&str) -> Result<Vec<u8>>) -> Result<Self> {
        let fighter = index.fighters.get(id).context("no such fighter")?;
        let look = fighter.models.get(costume).context("no such costume")?;
        let open = |file: &str| Model::open(file, &read(file)?);
        let mut models = look.forms.iter().map(|f| open(&f.file)).collect::<Result<Vec<_>>>()?;
        let goku = index.fighters.iter().find(|f| f.name == "Goku").context("no Goku")?;
        // The common motions are in the file of the disc's first Goku.
        let mut common = open(&goku.models.first().context("no Goku")?.file)?;
        let book = |file: &str| serde_json::from_slice(&read(file)?).with_context(|| file.to_owned());
        let first = models.first_mut().context("no form")?;
        let kit = Kit::new(first, &mut common, book(&fighter.moves)?, &book("moves/common.json")?, look.forms.len())?;
        let hip = first.node("WAIST").context("no hip")?;
        let mut high = |id: u16| Ok::<_, anyhow::Error>(first.place(kit.get(id).clip, 0., hip)?.y * SCALE);
        let down = high(id::STAND)? - high(id::CLASH[0])?;
        let blow = kit.roots.iter().map(|n| kit.commands[*n].ground).find(|i| !kit.get(*i).strikes.is_empty());
        let head = |m: &Model| {
            let (head, parents) = (m.node("HEAD"), m.parents());
            let under = |n: &usize| std::iter::successors(Some(*n), |n| parents[*n]).any(|n| Some(n) == head);
            (0..parents.len()).filter(under).collect()
        };
        let data = Data {
            heads: models.iter().map(head).collect(),
            rigs: models.iter_mut().map(rig).collect::<Result<_>>()?,
            models: Mutex::new(models),
            voice: fighter.voice.clone(),
            down,
            blow: blow.context("no blow")?,
        };
        ensure!(data.rigs.iter().all(|r| r.legs().is_some()), "no legs");
        let kit = Arc::new(kit);
        let mut guest = Self {
            data: Arc::new(data),
            fight: Fight::new(vec![kit; 2], &[0, 0], true),
            health: 10000,
            floor: 0.,
            cpu: None,
            seed: 7 + 40503 * id as u32,
            sent: None,
            stunned: 0,
            low: false,
            top: 1.6,
            throw: None,
            pair: None,
            last: Default::default(),
            shown: Default::default(),
            gaze: Vec2::ZERO,
            calls: vec![],
        };
        guest.reset(Vec3::ZERO, Vec3::X);
        Ok(guest)
    }

    pub fn me(&self) -> &Player {
        &self.fight.players[0]
    }
    pub fn kit(&self) -> &Kit {
        &self.fight.kits[0]
    }
    pub fn shots(&self) -> &[Shot] {
        &self.fight.shots
    }
    pub fn impacts(&self) -> &[Impact] {
        &self.fight.impacts
    }
    pub fn ticks(&self) -> u32 {
        self.fight.ticks
    }
    pub fn floor(&self) -> f32 {
        self.floor
    }
    /// Which form they are in, from 0.
    pub fn form(&self) -> usize {
        self.me().form.min(self.data.rigs.len() - 1)
    }
    pub fn rig(&self) -> Rig {
        self.data.rigs[self.form()].clone()
    }
    /// Of [`Self::partner_pose`].
    pub fn partner_rig(&self) -> Rig {
        self.data.rigs[0].clone()
    }
    pub fn matrices(&self) -> Vec<Mat4> {
        self.shown[0].clone()
    }
    pub fn partner_pose(&self) -> Vec<Mat4> {
        self.shown[1].clone()
    }
    fn joint(&self, i: usize, joint: Joint) -> Option<Vec3> {
        let slot = self.data.rigs[if i == 0 { self.form() } else { 0 }].slot(joint)?;
        self.shown[i].get(slot).map(|m| m.w_axis.truncate())
    }
    /// A clash carries both along, and the camera and the walls follow.
    fn stands(&self, i: usize) -> Vec3 {
        let p = &self.fight.players[i];
        let at = match self.joint(i, Joint::Hips) {
            Some(hips) if self.throw == Some(Throw::Clash) => flat_of(hips),
            _ => p.pos,
        };
        on(at, self.floor + p.y)
    }
    pub fn position(&self) -> Vec3 {
        self.stands(0)
    }
    pub fn motion(&self) -> String {
        format!("budokai3_{:x}", self.me().id)
    }
    pub fn checksum(&self) -> u64 {
        let p = self.me();
        let of = |p: &Player| [p.pos.x, p.pos.y, p.y, p.turn, p.frame, p.ki, p.tired].map(f32::to_bits);
        let shots = self.fight.shots.iter().flat_map(|s| s.at.to_array()).map(f32::to_bits);
        let own = [self.health as u32, p.id.into(), p.form as u32, p.hyper.into(), p.serial];
        shots
            .chain(of(p))
            .chain(own)
            .fold(0xcbf2_9ce4_8422_2325, |h, n| (h ^ u64::from(n)).wrapping_mul(0x100_0000_01b3))
    }
    pub fn set_cpu(&mut self, play: bool) {
        // two of them in one match do not think alike
        let seed = self.seed ^ (self.me().pos.x * 1000.) as i32 as u32;
        self.cpu = play.then(|| self.cpu.take().unwrap_or_else(|| Cpu::new(seed)));
    }
    /// They stand and may do as they please.
    pub fn free(&self) -> bool {
        self.health > 0 && self.me().free()
    }
    pub fn shift(&mut self, d: Vec3) {
        let f = &mut self.fight;
        f.players.iter_mut().for_each(|p| p.pos += flat_of(d));
        let flat = d.with_y(0.);
        f.shots.iter_mut().for_each(|s| (s.at, s.from) = (s.at + flat, s.from + flat));
        f.impacts.iter_mut().for_each(|i| i.at += flat);
        let last = self.last.iter_mut().flat_map(|l| [&mut l.from, &mut l.shown]);
        last.chain(&mut self.shown).flatten().for_each(|m| m.w_axis += d.extend(0.));
        self.floor += d.y;
    }
    pub fn set_floor(&mut self, y: f32) {
        self.shift(Vec3::Y * (y - self.floor));
    }

    pub fn pose(&mut self, at: Vec3, forward: Vec3) {
        let (spot, way) = (flat_of(at), flat_of(forward).normalize_or(Vec2::X));
        let f = &mut self.fight;
        let old = f.players[0].clone();
        for (i, at) in [spot, spot + way * 3.].into_iter().enumerate() {
            f.players[i] = Player::new(at, 0, 1 - i);
            f.players[i].turn = towards(if i == 0 { way } else { -way });
            f.players[i].serial = old.serial + 1;
        }
        let p = &mut f.players[0];
        (p.hp, p.form, p.ki, p.hyper, p.tired) = (points(self.health), old.form, old.ki, old.hyper, old.tired);
        f.shots.clear();
        f.impacts.clear();
        f.events.clear();
        (f.ultimate, f.right) = (None, way);
        self.floor = at.y;
        (self.sent, self.stunned, self.throw, self.pair) = (None, 0, None, None);
        (self.last, self.gaze) = (Default::default(), Vec2::ZERO);
        self.calls.clear();
        self.settle(None);
    }
    /// How long it takes, in ticks.
    pub fn win(&mut self, at: Vec3, forward: Vec3) -> u32 {
        self.pose(at, forward);
        let kit = self.fight.kits[0].clone();
        let id = if kit.has(id::WIN) { id::WIN } else { id::STAND };
        self.fight.players[0].enter(Act::Pose, id);
        self.settle(None);
        kit.get(id).ticks as u32 + 60
    }
    /// The same before the first round; 0: they have no entrance.
    pub fn enter(&mut self, at: Vec3, forward: Vec3) -> u32 {
        self.pose(at, forward);
        let kit = self.fight.kits[0].clone();
        if !kit.has(id::INTRO) {
            return 0;
        }
        self.fight.players[0].enter(Act::Pose, id::INTRO);
        self.settle(None);
        kit.get(id::INTRO).ticks as u32
    }
    pub fn reset(&mut self, at: Vec3, other: Vec3) {
        self.health = 10000;
        let p = &mut self.fight.players[0];
        (p.form, p.ki, p.hyper, p.tired) = (0, 3. * KI, false, 0.);
        self.pose(at, other - at);
    }

    /// Takes the picture of this tick. `foe`: the other's head.
    fn settle(&mut self, foe: Option<Vec3>) {
        let data = self.data.clone();
        let Ok(mut models) = data.models.lock() else { return };
        for i in 0..2 {
            if i == 1 && self.pair.is_none() {
                (self.last[1], self.shown[1]) = (Last::default(), vec![]);
                continue;
            }
            let p = &self.fight.players[i];
            let m = self.fight.kits[i].get(p.id);
            let clash = self.throw == Some(Throw::Clash);
            // (both of a clash play it about the thrower)
            let (way, about) = if clash {
                (self.fight.kits[0].get(id::CLASH[0]).root(0.), &self.fight.players[0])
            } else {
                (m.root(p.frame), p)
            };
            let base = about.pos - turned(way, about.turn);
            let y = self.floor + p.y + if clash { data.down } else { 0. };
            let place = Mat4::from_translation(on(base, y))
                * Mat4::from_rotation_y(about.turn)
                * Mat4::from_scale(Vec3::splat(SCALE));
            // (a broken clip leaves the last picture)
            let _ = view::pose(&mut models, &mut self.last[i], p, m, place);
            self.shown[i] = metres(&self.last[i].shown);
        }
        let (free, turn) = (self.free(), self.me().turn);
        let list = &data.heads[self.form()];
        let Some(head) = self.joint(0, Joint::Head) else { return };
        let face = ahead(turn);
        let wish = foe.filter(|_| free).map_or(Vec2::ZERO, |foe| {
            let way = foe - head;
            let side = around(towards(flat_of(way)) - turn);
            Vec2::new(side.clamp(-0.7, 0.7), way.y.atan2(flat_of(way).length().max(0.3)).clamp(-0.45, 0.45))
        });
        self.gaze += (wish - self.gaze) * 0.15;
        let turn = Quat::from_rotation_y(self.gaze.x) * Quat::from_axis_angle(on(face, 0.).cross(Vec3::Y), self.gaze.y);
        let turn = Mat4::from_translation(head) * Mat4::from_quat(turn) * Mat4::from_translation(-head);
        list.iter().for_each(|n| self.shown[0][*n] = turn * self.shown[0][*n]);
    }

    /// Makes no sound, for whoever does not step now.
    pub fn hush(&mut self) {
        self.calls.clear();
    }
    pub fn calls(&self) -> &[Call] {
        &self.calls
    }
    fn hear(&mut self) {
        let n = self.fight.ticks as usize;
        for e in self.fight.events.drain(..) {
            // (the other's voice is of their own game)
            if !matches!(e, Event::Cue(1, ..) | Event::Cry(1, _)) {
                self.calls.push(e.sound(n, |_| &self.data.voice));
            }
        }
    }

    /// The other one's place, and about what they do.
    fn mirror(&mut self, other: &View) {
        let busy = other.windup.as_ref().map(|w| &w.0).or(other.attack.as_ref());
        let coming = other.windup.as_ref().map_or(0, |w| w.1) as f32;
        self.low = busy.is_some_and(|a| a.level == Level::Low);
        self.stunned = self.stunned.saturating_sub(1);
        self.sent = self.sent.filter(|_| other.air && !other.down);
        let (sent, stunned, blow) = (self.sent, self.stunned > 0, self.data.blow);
        let from = self.kit().get(blow).strikes.first().map_or(0., |s| s.from);
        let s = &mut self.fight.players[1];
        (s.act, s.id) = match () {
            _ if other.down => (Act::Down(false), id::LIE),
            _ if sent.is_some() => (sent.unwrap_or(Act::Blown), id::BLOWN),
            _ if stunned => (Act::Hurt, id::HURT + 7),
            _ if other.attacking => (Act::Attack, blow),
            _ if other.guard => (Act::Guard, id::GUARD),
            _ => (Act::Free, id::STAND),
        };
        s.frame = if other.attacking && busy.is_some() { (from - coming).max(0.) } else { from + 20. };
        s.held = if other.guard { G } else { 0 };
        s.pos = flat_of(other.position);
        s.y = (other.position.y - self.floor).max(0.);
        s.turn = towards(flat_of(other.forward));
        s.hp = points(other.health);
        s.since = s.since.saturating_add(1);
        self.top = other.head.unwrap_or(other.position + Vec3::Y * 1.6).y;
    }

    pub fn step(&mut self, pad: Pad, other: &View, axis: Vec3, phase: Stage) {
        self.calls.clear();
        self.pair = None;
        self.throw = None;
        self.mirror(other);
        let fights = phase == Stage::Fight && self.health > 0;
        self.fight.right = flat_of(axis).normalize_or(Vec2::X);
        let ways = [(pad.up, UP), (pad.right, RIGHT), (pad.down, DOWN), (pad.left, LEFT)];
        let mut held =
            ways.into_iter().fold(u16::from(pad.buttons & 15), |all, (on, bit)| if on { all | bit } else { all });
        if let Some(cpu) = &mut self.cpu {
            held = cpu.pad(&self.fight, 0);
        }
        self.age();
        let f = &mut self.fight;
        f.phase = if fights { Phase::Fight } else { Phase::Over(0) };
        f.feel(0, if fights { held } else { 0 });
        // (nobody else of this game is up in the air to stay for)
        f.players[0].since = 999;
        let had = f.players[0].hp;
        if fights {
            f.control(0);
        } else if f.players[0].free() && f.players[0].act != Act::Free {
            let kit = f.kits[0].clone();
            f.players[0].rest(&kit);
        }
        f.advance(0);
        f.fly();
        f.players[0].fresh = false;
        // A new form mends a little.
        let more = f.players[0].hp - had;
        if more > 0 {
            self.health = (self.health + more * 10000 / HP).min(10000);
        }
        self.hear();
        self.settle(Some(other.head.unwrap_or(other.position + Vec3::Y * 1.6)));
    }
    fn age(&mut self) {
        let f = &mut self.fight;
        f.ticks = f.ticks.wrapping_add(1);
        f.impacts.iter_mut().for_each(|i| i.age += 1);
        f.impacts.retain(|i| i.age < 18);
    }

    /// The parts of the body.
    fn parts(&self) -> Vec<Sweep> {
        use Joint::*;
        let grow = self.kit().tall / 1.5;
        let list = [
            (Head, 0.17),
            (Chest, 0.22),
            (Hips, 0.2),
            (ElbowL, 0.1),
            (HandL, 0.1),
            (ElbowR, 0.1),
            (HandR, 0.1),
            (KneeL, 0.13),
            (FootL, 0.1),
            (KneeR, 0.13),
            (FootR, 0.1),
        ];
        let part = |(joint, radius)| self.joint(0, joint).map(|at| Sweep { from: at, to: at, radius: radius * grow });
        list.into_iter().filter_map(part).collect()
    }
    /// What others bump into: a column, which nobody slides under.
    pub fn body(&self) -> Vec<Sweep> {
        let p = self.me();
        if matches!(p.act, Act::Down(_) | Act::Launched | Act::Blown | Act::Chase) || self.health <= 0 {
            return vec![];
        }
        let at = |y: f32| self.position() + Vec3::Y * y * self.kit().tall;
        [0.25, 0.5, 0.8].map(|y| Sweep { from: at(y), to: at(y), radius: BODY / 2. }).into()
    }

    /// In which of the disc's states the other is, for what a blow does to them: whatever they do, but not guard.
    fn state(&self) -> usize {
        let (p, foe) = (self.me(), &self.fight.players[1]);
        match foe.act {
            Act::Launched => 2,
            Act::Blown => 4,
            _ if around(p.turn + PI - foe.turn).abs() > 1.9 => 3,
            Act::Hurt => 7,
            _ => 0,
        }
    }
    /// The strikes of the move that are out, and did not land yet.
    fn strikes(&self) -> impl Iterator<Item = (usize, &crate::moves::Strike)> {
        let p = self.me();
        let m = self.kit().get(p.id);
        let strikes = if matches!(p.act, Act::Attack | Act::Change(_)) { &m.strikes[..] } else { &[] };
        strikes.iter().enumerate().take(30).filter(|(n, s)| p.used & 1 << *n == 0 && m.out(s, p.frame))
    }
    /// From the body to the fist, and as far as the next body stands: who is that close is struck by any blow.
    fn reach(&self, s: &crate::moves::Strike) -> Sweep {
        let p = self.me();
        let k = ((p.frame - s.from) as usize).min(s.path.len().saturating_sub(1));
        let at = s.path.get(k).copied().unwrap_or_default();
        let to = p.pos + turned(Vec2::new(at.x, at.z.max(BODY)), p.turn);
        let y = self.floor + p.y + at.y;
        let y = y - (y - self.top).clamp(0., if s.seizes() { f32::MAX } else { SPARE });
        Sweep { from: on(p.pos, y), to: on(to, y), radius: s.size }
    }
    /// What strikes now, its rows, and where.
    fn out(&self) -> Option<(Out, [Row; 8], Sweep)> {
        for (n, s) in self.strikes() {
            let rows = self.kit().hits[s.hit];
            let row = rows[self.state()];
            let lies = matches!(self.fight.players[1].act, Act::Down(_));
            if row.1 != 3 && (row.0, row.1, row.2) != (0, 0, 0) && (!lies || s.flags == 0x20) {
                return Some((Out::Limb(n), rows, self.reach(s)));
            }
        }
        let foe = self.fight.players[1].pos;
        let near = |s: &Shot| flat_of(s.at).distance(foe);
        let live = self.fight.shots.iter().enumerate().filter(|s| !s.1.spent);
        let (n, s) = live.min_by(|a, b| near(a.1).total_cmp(&near(b.1)))?;
        let up = Vec3::Y * self.floor;
        Some((Out::Shot(n), s.rows(), Sweep { from: s.at - s.way + up, to: s.at + up, radius: s.size }))
    }
    /// How far a motion of being struck carries, and how long it is.
    fn slide(&self, id: u16, carry: f32) -> (Impulse, u32) {
        let m = self.kit().get(id);
        let long = m.end.min(SHAKEN);
        let travel = (m.root(long) - m.root(0.)).length() * carry;
        (Impulse { speed: 3. * travel / long.max(1.), travel }, long as u32)
    }
    fn strike(&self, rows: &[Row; 8], flags: u16, volumes: Vec<Sweep>, high: f32) -> Attack {
        let (from, foe) = (self.me(), &self.fight.players[1]);
        let state = self.state();
        let combo = if foe.since < 60 { foe.combo + 1 } else { 1 };
        // (one who strikes themselves is met in the middle of it)
        let [plain, counter] = [state, 1].map(|kind| {
            let row = &rows[kind];
            let damage = takes(from, foe, combo, kind, row) * 10000 / HP;
            let (_, effect, x, f1, f2) = *row;
            let away = flight(effect, f1, f2);
            let part = if effect == 0 {
                let carry = if f1 == 0. { 1. } else { f1.abs().min(2.) } * 0.85;
                self.slide(id::HURT + x.max(0) as u16, carry)
            } else if effect == 1 {
                (Impulse { speed: away.0, travel: away.0 * 2. * away.1 / GRAVITY }, 0)
            } else {
                // (what is sent far slows down on its way)
                let air = 2. * away.1 / (GRAVITY * 0.35);
                (Impulse { speed: away.0, travel: away.0 * (1. - 0.975f32.powf(air)) / 0.025 }, 0)
            };
            (damage, effect != 0, part)
        });
        let (_, effect, x, ..) = rows[5];
        let (guard, held) = if effect == 4 {
            self.slide(112 + x.clamp(0, 11) as u16, 1.)
        } else {
            self.slide(id::HURT + x.max(0) as u16, 0.85)
        };
        let (_, effect, _, f1, f2) = rows[state];
        let up = flight(effect, f1, f2).1;
        let gravity = if effect == 1 { GRAVITY } else { GRAVITY * 0.35 };
        let bone_high = high - self.floor - from.y;
        Attack {
            name: self.motion(),
            level: match () {
                _ if matches!(foe.act, Act::Down(_)) && flags == 0x20 => Level::Ground,
                _ if bone_high > 0.8 * self.kit().tall => Level::High,
                _ => Level::Mid,
            },
            damage: plain.0,
            native_damage: rows[state].0.into(),
            impulses: Some([plain.2.0, counter.2.0, guard]),
            turn: None,
            limb: 0,
            kick: from.command(self.kit()).map(|c| c.buttons & (P | K) == K),
            stun: plain.2.1,
            knockdown: plain.1,
            counter_knockdown: counter.1,
            // over the hips
            rise: Some((up * up / (2. * gravity) / (self.kit().tall * 0.55)).min(2.2)),
            counter_stun: counter.2.1,
            guard_stun: held,
            counter_damage: counter.0,
            unblockable: false,
            volumes,
        }
    }
    /// The blow to come of the move that is on, and in how many ticks.
    fn windup(&self) -> Option<(Attack, u32)> {
        let p = self.me();
        let m = self.kit().get(p.id);
        let s =
            m.strikes.iter().find(|s| p.act == Act::Attack && s.from > p.frame && self.kit().hits[s.hit][0].1 != 3)?;
        let high = self.floor + p.y + s.path.first()?.y;
        Some((self.strike(&self.kit().hits[s.hit], s.flags, vec![], high), (s.from - p.frame).ceil() as u32))
    }

    pub fn view(&self) -> View {
        let p = self.me();
        let down = matches!(p.act, Act::Down(_));
        let guard = matches!(p.act, Act::Guard | Act::Block) && p.held & G != 0;
        let out = self.out();
        let m = self.kit().get(p.id);
        View {
            position: self.position(),
            forward: on(ahead(p.turn), 0.),
            health: self.health,
            crouch: guard && self.low,
            guard,
            down: down || self.health == 0 && p.y <= 0.,
            air: !down && (p.flying || p.y > 0.05 || matches!(p.act, Act::Launched | Act::Blown)),
            attacking: p.act == Act::Attack
                && (!m.strikes.is_empty()
                    || p.command(self.kit()).is_some_and(|c| c.is(Command::BLAST | Command::DEATH))),
            invulnerable: !p.open() && !down,
            head: self.joint(0, Joint::Head),
            hurt: self.parts(),
            windup: self.windup().filter(|_| out.is_none()),
            attack: out.map(|(out, rows, volume)| {
                let flags = if let Out::Limb(n) = out { m.strikes[n].flags } else { 0 };
                self.strike(&rows, flags, vec![volume], volume.to.y)
            }),
        }
    }

    pub fn connected(&mut self, h: &Contact) {
        let Some((out, rows, volume)) = self.out() else { return };
        let state = if h.counter { 1 } else { self.state() };
        let f = &mut self.fight;
        match out {
            Out::Limb(n) => f.players[0].used |= 1 << n,
            Out::Shot(n) => f.shots[n].spent = true,
        }
        let (raw, effect, ..) = rows[state];
        let heavy = matches!(effect, 1 | 2) || raw >= 60;
        f.impacts.push(Impact { at: volume.to - Vec3::Y * self.floor, age: 0, blocked: h.blocked, heavy });
        if h.blocked {
            f.events.push(if rows[5].1 == 4 { Event::Block } else { Event::Break });
        } else {
            f.events.push(Event::Hit { heavy });
            let foe = &mut f.players[1];
            (foe.combo, foe.since) = (if foe.since < 60 { foe.combo + 1 } else { 1 }, 0);
            let p = &mut f.players[0];
            p.ki = (p.ki + if p.hyper { 0. } else { 45. }).min(FULL);
            self.sent = h.attack.knockdown.then_some(if effect == 2 { Act::Blown } else { Act::Launched });
            self.stunned = h.attack.stun;
        }
        self.hear();
    }

    pub fn hit(&mut self, h: &Contact, source: &View) {
        let kit = self.fight.kits[0].clone();
        let right = self.fight.right;
        let p = &mut self.fight.players[0];
        let way = flat_of(source.position) - p.pos;
        let turn = towards(way);
        let behind = around(turn - p.turn).abs() > 1.9;
        let toward = if way.dot(right) >= 0. { RIGHT } else { LEFT };
        // Ahead at the last moment, from a guard: it is gone, and behind the other.
        if h.blocked && p.held & toward != 0 && p.tap.1 < 12 && p.ki >= KI {
            p.ki -= KI;
            p.pos = flat_of(source.position - source.forward * (BODY + 0.25));
            p.turn = towards(flat_of(source.forward));
            p.rest(&kit);
            p.press = None;
            self.fight.events.push(Event::Vanish);
            return self.hear();
        }
        let row = match h.attack.level {
            Level::High => 0,
            Level::Mid => 1,
            _ => 2,
        };
        let which = if h.blocked { 2 } else { usize::from(h.counter) };
        let travel = h.attack.impulses.map_or(0.3, |i| i[which].travel).clamp(0., 6.);
        // (as far and as long as the other game sends them)
        let react = |p: &mut Player, act: Act, id: u16, stun: u32| {
            p.enter(act, id);
            let m = kit.get(id);
            let long = m.end.min(SHAKEN);
            p.pace = (long / stun.max(1) as f32).clamp(0.5, 3.);
            let own = (m.root(long) - m.root(0.)).length();
            p.carry = if own > 0.05 { (travel / own).min(4.) } else { 1. };
        };
        if h.blocked {
            react(p, Act::Block, GUARDED[row], h.attack.guard_stun);
            p.ki = (p.ki - 20.).max(0.);
            return;
        }
        let damage = h.attack.damage;
        self.health = (self.health - damage).max(0);
        p.hp = points(self.health);
        p.tired = (p.tired + 0.1 * (damage * HP / 10000) as f32).min(1000.);
        p.ki = (p.ki + 25.).min(FULL);
        if p.ki < p.form as f32 * KI * 0.5 && p.form > 0 {
            p.form -= 1; // the form cannot be held without ki
        }
        let heavy = damage > 700 || h.attack.knockdown;
        let lies = matches!(p.act, Act::Down(_));
        let falls = h.attack.knockdown || self.health == 0 || p.y > 0.05 || matches!(p.act, Act::Launched | Act::Blown);
        p.turn = if behind { turn + PI } else { turn };
        if lies {
            p.enter(p.act, p.id);
        } else if falls {
            let far = travel > 2.2;
            let gravity = GRAVITY * if far { 0.35 } else { 1. };
            let rise = h.attack.rise.unwrap_or(0.4) * kit.tall * 0.55;
            let up = (2. * gravity * rise).sqrt().max(0.05);
            let air = 2. * up / gravity;
            // (what is sent far slows down on its way)
            let push = if far { travel * 0.025 / (1. - 0.975f32.powf(air)) } else { travel / air };
            if far {
                p.enter(Act::Blown, id::BLOWN);
            } else {
                p.enter(Act::Launched, 138);
            }
            (p.push, p.up, p.flying) = (-way.normalize_or(Vec2::X) * push, up, false);
        } else {
            react(p, Act::Hurt, id::HURT + TAKEN[row][usize::from(heavy)], h.attack.stun);
        }
        let far = falls && !lies;
        self.fight.events.push(Event::Cry(0, if far { 2 } else { u8::from(heavy) }));
        self.hear();
    }

    /// Goes on by themselves, after another game had them.
    pub fn release(&mut self, v: &View) {
        self.health = v.health;
        self.pose(v.position, v.forward);
        if v.health <= 0 || v.down {
            self.fight.players[0].enter(Act::Down(false), id::LIE);
            self.settle(None);
        }
    }

    fn grabs(&self) -> Option<(usize, &crate::moves::Strike)> {
        self.strikes().find(|(_, s)| self.kit().hits[s.hit][self.state()].1 == 3)
    }
    pub fn grab(&self, other: &View) -> Option<Grab> {
        let (_, s) = self.grabs()?;
        let volumes = vec![self.reach(s)];
        Some(Grab { name: self.motion(), low: other.crouch, volumes })
    }
    pub fn begin_grab(&mut self, other: &View) {
        let Some((n, _)) = self.grabs() else { return };
        self.calls.clear();
        self.mirror(other);
        let f = &mut self.fight;
        f.players[0].used |= 1 << n;
        let ultimate = f.players[0].command(&f.kits[0]).is_some_and(|c| c.is(Command::ULTIMATE));
        let turn = f.players[0].turn + PI;
        let foe = &mut f.players[1];
        // what this throw takes is counted from here
        (foe.combo, foe.hurt, foe.since, foe.turn, foe.y) = (0, 0, 999, turn, 0.);
        foe.enter(Act::Held, id::HURT + if ultimate { 7 } else { 20 });
        self.pair = Some((other.health, foe.hp));
        if ultimate {
            f.ultimate = Some((0, 1, 0));
        } else {
            self.throw = Some(Throw::Caught(0));
        }
        self.settle(None);
    }
    /// `escape`: the other presses what breaks a throw, which nothing does in this game. True when it is over.
    pub fn step_grab(&mut self, _escape: bool) -> bool {
        self.calls.clear();
        self.age();
        let f = &mut self.fight;
        f.phase = Phase::Fight;
        if let Some((by, on, n)) = f.ultimate {
            f.rush(by, on, n);
        } else {
            f.advance(0);
            f.advance(1);
            match self.throw {
                Some(Throw::Caught(n)) if n < CATCH => {
                    let p = &f.players[0];
                    let at = p.pos + ahead(p.turn) * (BODY + 0.3);
                    f.players[1].pos = f.players[1].pos.lerp(at, 0.2);
                    self.throw = Some(Throw::Caught(n + 1));
                }
                Some(Throw::Caught(_)) => {
                    for (p, id) in f.players.iter_mut().zip(id::CLASH) {
                        p.enter(Act::Held, id);
                        p.pace = SLOW;
                    }
                    self.throw = Some(Throw::Clash);
                }
                Some(Throw::Clash) if f.players[0].frame >= APART => self.hurl(),
                _ => {}
            }
        }
        self.hear();
        self.settle(None);
        let foe = &self.fight.players[1];
        matches!(foe.act, Act::Down(_)) && foe.frame > 8.
    }
    /// The end of a clash: each goes on from where it brought them.
    fn hurl(&mut self) {
        let at = [0, 1].map(|i| flat_of(self.stands(i)));
        let f = &mut self.fight;
        f.players.iter_mut().zip(at).for_each(|(p, at)| p.pos = at);
        let kit = f.kits[0].clone();
        let way = (at[1] - at[0]).normalize_or(ahead(f.players[0].turn));
        f.players[0].turn = towards(way);
        f.hit(0, 1, &[(0, 3, 20, 0., 0.); 8], 0, on(at[1], kit.tall * 0.65), on(way, 0.));
        f.players[0].rest(&kit);
        self.throw = Some(Throw::Sent);
    }
    pub fn victim(&self) -> View {
        let p = &self.fight.players[1];
        let health = self.pair.map_or(0, |(had, start)| if p.hp <= 0 { 0 } else { had - (start - p.hp) * 10000 / HP });
        View {
            health: health.max(0),
            position: self.stands(1),
            forward: on(ahead(p.turn), 0.),
            down: matches!(p.act, Act::Down(_)),
            head: self.joint(1, Joint::Head),
            ..View::default()
        }
    }
}
/// Life in this game's points of what is left of 10000.
fn points(health: i32) -> i32 {
    if health > 0 { (health * HP / 10000).max(1) } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ok_pak_common::versus::{body_overlap, contacts};
    use std::path::Path;

    fn pad(buttons: u16) -> Pad {
        Pad { buttons: buttons as u8, ..Pad::default() }
    }
    /// True when the first caught the second.
    fn step(g: &mut [Guest; 2], pads: [Pad; 2]) -> bool {
        let seen = [g[0].view(), g[1].view()];
        for i in 0..2 {
            g[i].step(pads[i], &seen[1 - i], Vec3::X, Stage::Fight);
        }
        let seen = [g[0].view(), g[1].view()];
        for h in contacts([&seen[0], &seen[1]]) {
            g[h.attacker].connected(&h);
            g[1 - h.attacker].hit(&h, &seen[h.attacker]);
        }
        let axis = (seen[1].position - seen[0].position).with_y(0.).normalize_or(Vec3::X);
        let by = axis * body_overlap(&g[0].body(), &g[1].body(), axis) / 2.;
        g[0].shift(-by);
        g[1].shift(by);
        let v = g[1].view();
        g[0].grab(&v).is_some_and(|x| x.touches(&v))
    }
    fn place(g: &mut [Guest; 2], apart: f32) {
        let at = [Vec3::X * -apart / 2., Vec3::X * apart / 2.];
        (0..2).for_each(|i| g[i].reset(at[i], at[1 - i]));
        step(g, [pad(0); 2]);
    }
    fn throws(g: &mut [Guest; 2], who: &str) -> View {
        let other = g[1].view();
        g[0].begin_grab(&other);
        let bones = g[0].partner_rig().bind.len();
        let long = (0..900).find(|_| {
            let over = g[0].step_grab(false);
            let (own, theirs) = (g[0].matrices(), g[0].partner_pose());
            assert!(theirs.len() == bones && own.iter().chain(&theirs).all(|m| m.is_finite()), "{who}");
            over
        });
        assert!(long.is_some_and(|n| n > 20), "{who}: a throw of {long:?}");
        let v = g[0].victim();
        g[1].release(&v);
        v
    }

    /// `BUDOKAI3_ASSETS`: the pack's folder. Everybody stands, strikes, throws, changes, falls, gets up and wins.
    #[test]
    fn everybody_fights() {
        let Some(root) = std::env::var_os("BUDOKAI3_ASSETS") else { return };
        let root = &std::path::PathBuf::from(root);
        let index: Index = serde_json::from_slice(&std::fs::read(root.join("index.json")).unwrap()).unwrap();
        let (index, count) = (&index, index.fighters.len());
        let bad: Vec<String> = std::thread::scope(|s| {
            let part =
                |k| s.spawn(move || (k..count).step_by(8).flat_map(|id| fights(root, index, id)).collect::<Vec<_>>());
            let all: Vec<_> = (0..8).map(part).collect();
            all.into_iter().flat_map(|t| t.join().unwrap()).collect()
        });
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
    fn fights(root: &Path, index: &Index, id: usize) -> Vec<String> {
        let mut bad = vec![];
        let who = &index.fighters[id].name;
        let read = |f: &str| Ok(std::fs::read(root.join(f))?);
        let load = |id, look| Guest::load(index, id, look, &read).unwrap_or_else(|e| panic!("{who}: {e:#}"));
        let me = load(id, 0);
        let rig = me.rig();
        let bone = |j| rig.bind[rig.slot(j).unwrap()].w_axis.truncate();
        assert!(bone(Joint::HandL).x < -0.1 && bone(Joint::HandR).x > 0.1 && bone(Joint::Head).y > 0.5, "{who}");
        assert_eq!(rig.bind.len(), me.matrices().len());
        let mut g = [me.clone(), me];
        place(&mut g, 2.4);
        (0..40).for_each(|_| _ = step(&mut g, [pad(0); 2]));
        let feet = [Joint::FootL, Joint::FootR].map(|j| g[0].joint(0, j).unwrap().y);
        if !feet.iter().all(|y| (-0.05..0.6).contains(y)) {
            bad.push(format!("{who}: feet at {feet:?}"));
        }
        assert!(g[0].view().forward.x > 0.99 && g[1].view().forward.x < -0.99);
        // Each command's move that strikes hurts somebody at some distance, or catches them, and ends.
        let kit = g[0].fight.kits[0].clone();
        let (mut heard, mut done) = (0, vec![]);
        for (n, c) in kit.commands.iter().enumerate() {
            if done.contains(&c.ground) || kit.get(c.ground).strikes.is_empty() {
                continue;
            }
            done.push(c.ground);
            // (some go over who stands: they follow what sent the other up)
            let low = |s: &crate::moves::Strike| s.path.iter().any(|p| p.y < kit.tall + s.size + SPARE);
            let real = |s: &crate::moves::Strike| {
                s.flags != 0x20 && low(s) && kit.hits[s.hit][0].1 != 3 && kit.hits[s.hit][0].0 > 0
            };
            let strikes = kit.get(c.ground).strikes.iter().any(real);
            let (mut most, mut caught) = (0, false);
            for gap in [0.8, 1.1, 1.5, 2.2] {
                place(&mut g, gap);
                let p = &mut g[0].fight.players[0];
                p.enter(Act::Attack, c.ground);
                p.node = Some(n);
                let long = (0..500).find(|_| {
                    caught |= step(&mut g, [pad(0); 2]);
                    heard += g[0].calls().len();
                    caught || g[0].free() && g[0].fight.shots.is_empty()
                });
                most = most.max(10000 - g[1].health);
                if long.is_none() {
                    bad.push(format!("{who}: {:x} does not end, {}", c.ground, g[0].motion()));
                }
            }
            if strikes && most == 0
                || !strikes
                    && !caught
                    && most == 0
                    && kit.get(c.ground).strikes.iter().any(|s| kit.hits[s.hit][0].1 == 3)
                || most > 7000
            {
                bad.push(format!("{who}: {:x} takes {most}, catches {caught}", c.ground));
            }
        }
        assert!(heard > 100, "{who}: {heard} sounds");
        // guarded blows, and with the pad
        for (button, guard) in [(P, false), (P, true), (K, false), (K, true)] {
            place(&mut g, 1.1);
            (0..60).for_each(|t| {
                _ = step(&mut g, [pad(if t == 12 { button } else { 0 }), pad(if guard { G } else { 0 })])
            });
            if (g[1].health < 10000) == guard {
                bad.push(format!("{who}: button {button}, guarded {guard}: {}", g[1].health));
            }
        }
        // energy
        place(&mut g, 4.);
        (0..150).for_each(|t| _ = step(&mut g, [pad(if t == 2 { E } else { 0 }), pad(0)]));
        let blast =
            kit.roots.iter().map(|n| &kit.commands[*n]).any(|c| c.buttons == E && c.way == 0 && c.is(Command::BLAST));
        if g[1].health == 10000 && blast {
            bad.push(format!("{who}: no blast"));
        }
        // a throw, through a guard; the ultimate, which needs the hyper mode; and all forms
        for (hyper, buttons) in [(false, THROW), (true, ALL)] {
            place(&mut g, 1.1);
            (g[0].fight.players[0].hyper, g[0].fight.players[0].ki) = (hyper, FULL);
            let held = (0..90).any(|t| {
                step(&mut g, [pad(if (6..9).contains(&t) { buttons } else { 0 }), pad(if hyper { 0 } else { G })])
            });
            if !held {
                // (some ultimates are a beam or a rush of blows)
                if !hyper || g[1].health == 10000 && !g[0].me().hyper {
                    bad.push(format!("{who}: {buttons} does not catch, {} {}", g[0].motion(), g[1].health));
                }
                continue;
            }
            let v = throws(&mut g, who);
            if v.health > 9700 || v.health < 5000 || !v.down || v.position.distance(g[0].position()) > 9. {
                bad.push(format!("{who}: {buttons}: {v:?}"));
            }
            (0..300).for_each(|_| _ = step(&mut g, [pad(0); 2]));
            if !g[0].free() || !g[1].free() || g[1].position().y != 0. {
                bad.push(format!("{who}: after {buttons} {} {}", g[0].motion(), g[1].motion()));
            }
        }
        place(&mut g, 5.);
        for form in 1..kit.forms {
            g[0].fight.players[0].ki = FULL;
            (0..240).for_each(|t| _ = step(&mut g, [pad(if t < 3 { FORM } else { 0 }), pad(0)]));
            if g[0].form() != form || g[0].rig().bind.len() != g[0].matrices().len() {
                bad.push(format!("{who}: form {} for {form}", g[0].form()));
            }
        }
        let ticks = g[0].enter(Vec3::ZERO, Vec3::Z);
        let (first, mut moved, mut heard) = (g[0].matrices(), 0., 0);
        for _ in 0..ticks {
            step(&mut g, [pad(0); 2]);
            heard += g[0].calls().len();
            moved = first.iter().zip(g[0].matrices()).map(|(a, b)| a.w_axis.distance(b.w_axis)).fold(moved, f32::max);
        }
        println!("{who} enters in {ticks} ticks with {heard} sounds, moves by {moved:.1}");
        if ticks > 0 && moved < 0.1 {
            bad.push(format!("{who} enters like a statue"));
        }
        assert!(g[0].win(Vec3::ZERO, Vec3::Z) > 60);
        // two who play by themselves hit each other
        place(&mut g, 2.4);
        g.iter_mut().for_each(|g| g.set_cpu(true));
        for _ in 0..3600 {
            if step(&mut g, [pad(0); 2]) {
                throws(&mut g, who);
            }
            if g[0].health.min(g[1].health) <= 0 {
                break;
            }
        }
        if g[0].health.max(g[1].health) > 9000 && g[0].health.min(g[1].health) > 5000 {
            bad.push(format!("{who}: the computer: {} {}", g[0].health, g[1].health));
        }
        bad
    }
}
