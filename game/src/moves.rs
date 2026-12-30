//! What a fighter can do: the disc's commands, moves and hits (the builder's `moves/*.json`), with where each motion goes
//! and strikes measured on the fighter's own model.
use crate::model::{Model, SCALE};
use anyhow::{Context, Result, ensure};
use glam::{Mat4, Vec2, Vec3};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};

/// The buttons as the disc numbers them, which are the engine's four.
pub const P: u16 = 1;
pub const K: u16 = 2;
pub const G: u16 = 4;
pub const E: u16 = 8;

/// What a hit does to one who stands, strikes, flies... : damage, reaction, motion, and two measures.
pub type Row = (u16, u16, i16, f32, f32);

#[derive(Deserialize)]
struct Node {
    way: u16,
    buttons: u16,
    from: u16,
    to: u16,
    flags: u16,
    state: u16,
    skill: u16,
    cost: u16,
    ground: u16,
    air: u16,
    next: Vec<Node>,
}
#[derive(Deserialize)]
struct Touch {
    from: u16,
    to: u16,
    hit: usize,
    flags: u16,
    bone: u16,
    size: u8,
}
#[derive(Deserialize)]
struct Raw {
    clip: String,
    cancel: Option<u16>,
    end: Option<u16>,
    #[serde(default)]
    hits: Vec<Touch>,
    #[serde(default)]
    slides: Vec<(u16, f32)>,
    #[serde(default)]
    speeds: Vec<(u16, f32)>,
    /// Frame, kind, number.
    #[serde(default)]
    cues: Vec<(u16, u32, u32)>,
}
#[derive(Deserialize)]
pub struct Book {
    commands: Vec<Node>,
    moves: BTreeMap<u16, Raw>,
    hits: Vec<[Row; 8]>,
}

/// What to press: `way` is 0 for any direction, 1 ahead, 2 back. After another, within its frames `from` to `to`.
#[derive(Clone, Debug, Default)]
pub struct Command {
    pub way: u16,
    pub buttons: u16,
    pub from: f32,
    pub to: f32,
    pub flags: u16,
    pub state: u16,
    pub skill: u16,
    pub cost: f32,
    pub ground: u16,
    pub air: u16,
    pub next: Vec<usize>,
}
impl Command {
    pub const BLAST: u16 = 1;
    pub const DEATH: u16 = 2;
    pub const TRANSFORM: u16 = 4;
    pub const ULTIMATE: u16 = 8;
    pub const HYPER: u16 = 0x400;
    /// On the buttons of plain blows; the disc does not say when.
    pub const RARE: u16 = 0x1000;
    pub fn is(&self, flag: u16) -> bool {
        self.flags & flag != 0
    }
}

#[derive(Clone, Debug, Default)]
pub struct Strike {
    pub from: f32,
    pub to: f32,
    pub hit: usize,
    pub flags: u16,
    pub size: f32,
    /// Where it is on each of its frames: sideways, up and ahead of the fighter's own place.
    pub path: Vec<Vec3>,
}

#[derive(Clone, Debug, Default)]
pub struct Move {
    pub clip: usize,
    /// How long the motion is, when another may begin, and when it is over: frames of a sixtieth.
    pub ticks: f32,
    pub cancel: f32,
    pub end: f32,
    /// Where the hip is over the floor, every other frame, in metres; ahead is +y.
    pub root: Vec<Vec2>,
    pub strikes: Vec<Strike>,
    pub slides: Vec<(f32, f32)>,
    pub speeds: Vec<(f32, f32)>,
    /// When it lets go of its energy.
    pub fire: f32,
    /// The hands at that moment: sideways, up and ahead of the fighter's own place.
    pub hands: Option<Vec3>,
    /// Sounds: the frame, whether it is the voice, and which of the bank.
    pub cues: Vec<(f32, bool, u8)>,
}
fn at(keys: &[(f32, f32)], frame: f32, none: f32) -> f32 {
    keys.iter().rev().find(|k| k.0 <= frame).map_or(none, |k| k.1)
}
impl Strike {
    /// The one a scene goes on from: it finds whoever is there, however high the fighter is.
    pub fn seizes(&self) -> bool {
        self.flags & 0x40 != 0
    }
}

impl Move {
    pub fn root(&self, frame: f32) -> Vec2 {
        let at = frame.clamp(0., self.ticks) / 2.;
        let i = (at as usize).min(self.root.len().saturating_sub(1));
        let j = (i + 1).min(self.root.len().saturating_sub(1));
        self.root.get(i).zip(self.root.get(j)).map_or(Vec2::ZERO, |(a, b)| a.lerp(*b, at.fract()))
    }
    /// Metres it slides ahead on this frame.
    pub fn slide(&self, frame: f32) -> f32 {
        at(&self.slides, frame, 0.).clamp(-2., 2.) * SCALE
    }
    pub fn speed(&self, frame: f32) -> f32 {
        at(&self.speeds, frame, 1.).clamp(0.2, 3.)
    }
    /// Whether a strike is out on this frame. A fast motion does not pass over a short one.
    pub fn out(&self, s: &Strike, frame: f32) -> bool {
        frame >= s.from && frame <= s.to + self.speed(frame).max(1.)
    }
}

/// The numbers of the motions every fighter has.
pub mod id {
    pub const STAND: u16 = 0;
    pub const GUARD: u16 = 2;
    pub const WALK: u16 = 3;
    pub const BACK: u16 = 4;
    pub const STEP: u16 = 5;
    pub const HOP: u16 = 6;
    pub const LEFT: u16 = 7;
    pub const RIGHT: u16 = 8;
    pub const DASH: u16 = 10;
    pub const DASH_BACK: u16 = 13;
    pub const CHARGE: u16 = 16;
    pub const ASIDE: u16 = 18;
    pub const LIE: u16 = 42;
    pub const RISE: u16 = 43;
    pub const PRONE: u16 = 36;
    pub const PRONE_RISE: u16 = 37;
    pub const BLOWN: u16 = 148;
    pub const HURT: u16 = 64;
    pub const AIR: u16 = 256;
    pub const TAUNT: u16 = 0x2d0;
    pub const INTRO: u16 = 0x280;
    pub const WIN: u16 = 0x2a0;
    pub const POWER: u16 = 0x2e0;
    /// Two in each other's reach, who strike and are thrown apart: of a scene both dash through.
    pub const CLASH: [u16; 2] = [0x41a, 0x458];
}
/// What is used besides the commands' own moves.
fn wanted(i: u16) -> bool {
    (0..=22).contains(&i)
        || (34..=53).contains(&i)
        || (64..=160).contains(&i)
        || (256..=278).contains(&i)
        || (320..=400).contains(&i)
        || [id::TAUNT, id::INTRO, id::WIN, id::POWER, id::POWER + 8, id::POWER + 16, id::CLASH[0], id::CLASH[1]]
            .contains(&i)
}

/// A fighter's whole art.
#[derive(Clone, Debug, Default)]
pub struct Kit {
    /// Height of the head in the stance.
    pub tall: f32,
    pub commands: Vec<Command>,
    pub roots: Vec<usize>,
    pub moves: HashMap<u16, Move>,
    pub hits: Vec<[Row; 8]>,
    /// How many forms there are.
    pub forms: usize,
}
impl Kit {
    pub fn get(&self, id: u16) -> &Move {
        static NONE: std::sync::LazyLock<Move> = std::sync::LazyLock::new(Move::default);
        self.moves.get(&id).or_else(|| self.moves.get(&id::STAND)).unwrap_or(&NONE)
    }
    pub fn has(&self, id: u16) -> bool {
        self.moves.contains_key(&id)
    }
    fn command(&mut self, n: Node) -> usize {
        let next = n.next.into_iter().map(|n| self.command(n)).collect();
        self.commands.push(Command {
            way: n.way,
            buttons: n.buttons,
            from: n.from.into(),
            to: n.to.into(),
            flags: n.flags,
            state: n.state,
            skill: n.skill,
            cost: n.cost.into(),
            ground: n.ground,
            air: n.air,
            next,
        });
        self.commands.len() - 1
    }
}

struct Find<'a> {
    m: &'a mut Model,
    common: &'a mut Model,
    hip: usize,
    head: usize,
    feet: Vec<usize>,
    hands: [usize; 2],
    tall: f32,
    /// This fighter's legs against those the common motions were made for.
    legs: f32,
    /// The same for its own: some fighters have another's.
    own: f32,
    /// The ways of the hip already measured: many moves share a motion.
    ways: HashMap<usize, (f32, Vec<Vec2>)>,
}

impl Find<'_> {
    fn world(&mut self, clip: usize, secs: f32) -> Result<Vec<Mat4>> {
        self.m.world(Mat4::from_scale(Vec3::splat(SCALE)), &[(clip, secs)])
    }
    /// The share of the hip's height that puts the feet on the floor at this time.
    fn share(&mut self, clip: usize, secs: f32) -> Result<f32> {
        let at = self.world(clip, secs)?;
        let y = |n: usize| at[n].w_axis.y;
        let foot = self.feet.iter().map(|f| y(*f)).fold(f32::MAX, f32::min);
        Ok(if y(self.hip) > 0.1 { ((y(self.hip) - foot) / y(self.hip)).clamp(0.3, 1.5) } else { 1. })
    }
    fn own_clip(&self, name: &str) -> Option<usize> {
        self.m.index(name).filter(|_| !name.starts_with("Common"))
    }
    fn clip(&mut self, name: &str) -> Result<usize> {
        let own = self.own_clip(name);
        let clip = own.map_or_else(|| self.m.adopt(self.common, name), Ok)?;
        self.m.fit(clip, if own.is_some() { self.own } else { self.legs })?;
        Ok(clip)
    }
    fn way(&mut self, clip: usize) -> Result<(f32, Vec<Vec2>)> {
        if let Some(way) = self.ways.get(&clip) {
            return Ok(way.clone());
        }
        let ticks = (self.m.secs(clip)? * 60.).round().max(1.);
        let mut root = vec![];
        for k in 0..=(ticks / 2.).ceil() as u32 {
            let hip = self.m.place(clip, (k as f32 / 30.).min(ticks / 60.), self.hip)? * SCALE;
            root.push(Vec2::new(hip.x, hip.z));
        }
        self.ways.insert(clip, (ticks, root.clone()));
        Ok((ticks, root))
    }
    /// The hand that is farther ahead, or between both where they are together.
    fn hands(&mut self, clip: usize, secs: f32) -> Result<Option<Vec3>> {
        let at = self.world(clip, secs)?;
        let list = ["RHANDROT", "LHANDROT"].map(|n| self.m.node(n).map(|n| at[n].w_axis.truncate()));
        let [Some(a), Some(b)] = list else { return Ok(None) };
        let hand = if a.distance(b) < 0.45 {
            (a + b) / 2.
        } else if a.z > b.z {
            a
        } else {
            b
        };
        let hip = at[self.hip].w_axis;
        Ok(Some(hand - Vec3::new(hip.x, 0., hip.z)))
    }
    /// `ground`: a blow that begins on the floor.
    fn read(&mut self, raw: &Raw, pose: bool, ground: bool) -> Result<Move> {
        // The poses are some other body's: each is set on the floor by itself.
        if pose && let Some(clip) = self.m.index(&raw.clip) {
            let secs = self.m.secs(clip)?;
            let mut share = 0f32;
            for k in 0..=8 {
                share = share.max(self.share(clip, secs * k as f32 / 8.)?);
            }
            self.m.fit(clip, share)?;
        }
        // The blows were made for one body, whoever has them, and not for the one in the fighter's own stance.
        if ground && let Some(clip) = self.own_clip(&raw.clip) {
            let share = self.share(clip, 0.)?;
            self.m.fit(clip, share)?;
        }
        let clip = self.clip(&raw.clip)?;
        let (ticks, root) = self.way(clip)?;
        let keys = |list: &[(u16, f32)]| list.iter().map(|k| (f32::from(k.0), k.1)).collect::<Vec<_>>();
        let cue = |kinds: &[(u32, u32)]| raw.cues.iter().find(|c| kinds.contains(&(c.1, c.2))).map(|c| f32::from(c.0));
        let fire = cue(&[(0, 0x66)])
            .or_else(|| cue(&[(0, 0), (0, 1), (0, 0x32), (0, 0x33), (0, 0x34), (0, 0x35)]))
            .unwrap_or(ticks * 0.4);
        // (an end before its own strike is none: such a move only waits for the next)
        let last = raw.hits.iter().filter(|t| t.flags != 4).map(|t| t.to).max().unwrap_or(0);
        let end = raw.end.filter(|e| *e > last).map_or(ticks, f32::from).clamp(1., ticks);
        let mut out = Move {
            clip,
            ticks,
            root,
            cancel: raw.cancel.map(f32::from).filter(|c| *c > 0. && *c < end).unwrap_or(end),
            end,
            slides: keys(&raw.slides),
            speeds: keys(&raw.speeds),
            fire: fire.min(end - 1.).max(0.),
            cues: (raw.cues.iter())
                .filter(|c| matches!(c.1, 1..=3) && c.2 < 100)
                .map(|c| (f32::from(c.0), c.1 == 3, c.2 as u8))
                .collect(),
            strikes: vec![],
            hands: self.hands(clip, fire.min(end - 1.).max(0.) / 60.)?,
        };
        // A record of nothing (4) only tells that a strike is coming.
        for t in raw.hits.iter().filter(|t| t.flags != 4) {
            let size = if t.size == 0 { 20 } else { t.size };
            let mut path = vec![];
            for frame in t.from..=t.to.max(t.from) {
                let at = self.world(clip, f32::from(frame) / 60.)?;
                let place = |n: usize| at[n].w_axis.truncate();
                let hip = place(self.hip);
                let far = |list: &[usize]| list.iter().map(|n| place(*n)).max_by(|a, b| a.z.total_cmp(&b.z));
                let of = match t.bone {
                    4 | 5 => far(&self.feet),
                    8 | 9 | 14 | 15 | 3 => far(&self.hands),
                    18 | 1 => Some(hip),
                    2 => Some(place(self.head)),
                    _ => far(&[self.hands[0], self.hands[1], self.head]),
                };
                path.push(of.unwrap_or(hip) - Vec3::new(hip.x, 0., hip.z));
            }
            out.strikes.push(Strike {
                from: t.from.into(),
                to: t.to.into(),
                hit: t.hit,
                flags: t.flags,
                size: f32::from(size) * 0.1 * SCALE,
                path,
            });
        }
        Ok(out)
    }
}

impl Kit {
    pub fn new(m: &mut Model, common: &mut Model, own: Book, shared: &Book, forms: usize) -> Result<Self> {
        let node = |name: &str| m.node(name).with_context(|| format!("no {name} in {}", m.file));
        let mut f = Find {
            hip: node("WAIST")?,
            head: node("HEAD")?,
            feet: ["LFOOT1", "RFOOT1", "LFOOT2", "RFOOT2"].iter().filter_map(|n| m.node(n)).collect(),
            hands: [node("LHANDROT")?, node("RHANDROT")?],
            tall: 1.,
            legs: 1.,
            own: 1.,
            ways: HashMap::new(),
            m,
            common,
        };
        let first = f.m.adopt(f.common, "Common Main 000")?;
        f.legs = f.share(first, 0.)?;
        if let Some(clip) = own.moves.get(&id::STAND).and_then(|r| f.m.index(&r.clip)) {
            f.own = f.share(clip, 0.)?;
        }
        let mut kit = Self { hits: own.hits, forms, ..Default::default() };
        kit.roots = own.commands.into_iter().map(|n| kit.command(n)).collect();
        ensure!(!kit.roots.is_empty(), "no commands for {}", f.m.file);
        let grounds: std::collections::HashSet<u16> = kit.commands.iter().map(|c| c.ground).collect();
        let first = kit.roots.iter().find_map(|n| f.own_clip(&own.moves.get(&kit.commands[*n].ground)?.clip));
        let blows = first.map_or(Ok(f.own), |clip| f.share(clip, 0.))?;
        let stance = f.own;
        let mut ids: Vec<u16> = kit.commands.iter().flat_map(|c| [c.ground, c.air]).collect();
        ids.extend(own.moves.keys().chain(shared.moves.keys()).filter(|i| wanted(**i)));
        ids.sort_unstable();
        ids.dedup();
        let mine = kit.hits.len();
        kit.hits.extend(shared.hits.iter().copied());
        // (those on the ground first: some in the air share their motions)
        ids.sort_by_key(|i| !grounds.contains(i));
        for id in ids {
            let (pose, ground) = ([id::TAUNT, id::INTRO, id::WIN].contains(&id), grounds.contains(&id));
            f.own = if id < 0x200 { stance } else { blows };
            if let Some(raw) = own.moves.get(&id) {
                kit.moves.insert(id, f.read(raw, pose, ground)?);
            } else if let Some(raw) = shared.moves.get(&id) {
                let mut m = f.read(raw, pose, ground)?;
                m.strikes.iter_mut().for_each(|s| s.hit += mine);
                kit.moves.insert(id, m);
            }
        }
        for s in kit.moves.values_mut().flat_map(|m| &mut m.strikes) {
            ensure!(s.hit < kit.hits.len(), "no such hit");
        }
        let stand = kit.get(id::STAND).clip;
        f.tall = f.world(stand, 0.)?[f.head].w_axis.y;
        kit.tall = f.tall;
        Ok(kit)
    }
}
