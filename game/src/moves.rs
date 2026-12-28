//! What a fighter can do, found among the clips of their GLB. The disc's own move tables are not decoded: a strike's
//! button, height, reach and moment of contact are measured on its motion.
use crate::model::{Model, SCALE};
use anyhow::{Context, Result, ensure};
use glam::{Mat4, Vec2, Vec3};

pub const TICKS: f32 = 60.;

/// What a strike lands with: where it is farthest ahead of the hip.
#[derive(Clone, Copy, Debug)]
pub struct Strike {
    pub tick: u32,
    pub reach: f32,
    pub height: f32,
    /// The height as a share of the attacker's own: a child's punch to the face is no low kick.
    pub share: f32,
    /// 0 left hand, 1 right hand, 2 left foot, 3 right foot.
    pub limb: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Motion {
    pub clip: usize,
    pub ticks: u32,
    /// Where the hip is over the floor, 30 a second: motions carry their own steps, in metres, ahead is +y.
    pub root: Vec<Vec2>,
    pub strike: Option<Strike>,
    /// How far the feet sink under the floor: a motion that begins in the air is not fitted to it.
    pub sunk: f32,
}

impl Motion {
    pub fn root(&self, tick: u32) -> Vec2 {
        let at = tick.min(self.ticks) as f32 / 2.;
        let i = (at as usize).min(self.root.len().saturating_sub(1));
        let j = (i + 1).min(self.root.len().saturating_sub(1));
        self.root.get(i).zip(self.root.get(j)).map_or(Vec2::ZERO, |(a, b)| a.lerp(*b, at.fract()))
    }
    /// The disc's steps and dashes stay on the spot, the game moves them: metres a second.
    fn driven(mut self, speed: f32) -> Self {
        self.root.iter_mut().enumerate().for_each(|(k, r)| r.y = speed * k as f32 / 30.);
        self
    }
}

/// Heights a strike comes at, and is guarded at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    High,
    Mid,
    Low,
}
pub const LEVELS: [Level; 3] = [Level::High, Level::Mid, Level::Low];

impl Strike {
    pub fn level(&self) -> Level {
        match self.share {
            h if h >= 0.8 => Level::High,
            h if h >= 0.5 => Level::Mid,
            _ => Level::Low,
        }
    }
    pub fn damage(&self) -> i32 {
        3 + self.tick as i32 / 4 + if self.limb > 1 { 2 } else { 0 }
    }
}

/// Every motion a fighter uses.
#[derive(Clone, Debug, Default)]
pub struct Kit {
    /// Height of the head in the stance.
    pub tall: f32,
    pub stand: Motion,
    /// Ahead, back, left, right, and the dash ahead.
    pub walk: [Motion; 5],
    /// By button, then by the held direction: none, ahead, down.
    pub strikes: [[Motion; 3]; 4],
    pub blast: Motion,
    /// High and low.
    pub guard: [Motion; 2],
    /// By level.
    pub block: [Motion; 3],
    pub hurt: [Motion; 3],
    pub stagger: [Motion; 3],
    /// By level: on the back, on the back, on the face.
    pub fall: [Motion; 3],
    /// Face up and face down.
    pub down: [Motion; 2],
    pub rise: [Motion; 2],
    /// Powering up, for the start and for a win.
    pub pose: Motion,
}

struct Find<'a> {
    m: &'a mut Model,
    common: &'a mut Model,
    hip: usize,
    head: usize,
    feet: Vec<usize>,
    /// Hands, then ankles: left before right.
    limbs: [usize; 4],
    tall: f32,
    /// This fighter's legs against those the common motions were made for.
    legs: f32,
}

impl Find<'_> {
    fn world(&mut self, clip: usize, secs: f32) -> Result<Vec<Vec3>> {
        let w = self.m.world(Mat4::from_scale(Vec3::splat(SCALE)), &[(clip, secs)])?;
        Ok(w.iter().map(|w| w.w_axis.truncate()).collect())
    }
    /// The share of the hip's height that puts the feet on the floor as the clip begins.
    fn share(&mut self, clip: usize) -> Result<f32> {
        let at = self.world(clip, 0.)?;
        let foot = self.feet.iter().map(|f| at[*f].y).fold(f32::MAX, f32::min);
        Ok(if at[self.hip].y > 0.1 { ((at[self.hip].y - foot) / at[self.hip].y).clamp(0.3, 1.5) } else { 1. })
    }
    fn own(&mut self, clip: usize) -> Result<Motion> {
        let share = self.share(clip)?;
        self.m.fit(clip, share)?;
        self.motion(clip)
    }
    /// One of the motions every fighter shares. They are Goku's in the converter's files.
    fn shared(&mut self, slot: usize) -> Result<Motion> {
        let name = format!("Common Main {slot:03}");
        let known = self.m.index(&name).is_some();
        let clip = self.m.adopt(self.common, &name)?;
        if !known {
            self.m.fit(clip, self.legs)?;
        }
        self.motion(clip)
    }
    fn motion(&mut self, clip: usize) -> Result<Motion> {
        let secs = self.m.secs(clip)?;
        let mut out = Motion { clip, ticks: (secs * TICKS).round() as u32, ..Default::default() };
        let mut best: Option<(f32, Strike)> = None;
        for k in 0..=out.ticks.div_ceil(2) {
            let at = self.world(clip, (k as f32 / 30.).min(secs))?;
            let hip = at[self.hip];
            out.sunk = self.feet.iter().map(|f| -at[*f].y).fold(out.sunk, f32::max);
            out.root.push(Vec2::new(hip.x, hip.z));
            for (limb, p) in self.limbs.iter().map(|n| at[*n]).enumerate() {
                // A foot on its way or on the floor is a step, not a kick.
                let (reach, kick) = (p.z - hip.z, limb > 1);
                if kick && (p.y < 0.2 * self.tall || reach < 0.42 * self.tall) || k < 3 {
                    continue;
                }
                let score = reach + if kick { 1. } else { 0. };
                if best.is_none_or(|b| score > b.0) {
                    let share = p.y / self.tall;
                    best = Some((score, Strike { tick: k * 2, reach, height: p.y, share, limb }));
                }
            }
        }
        out.strike = best.map(|b| b.1);
        Ok(out)
    }
}

impl Kit {
    pub fn new(m: &mut Model, common: &mut Model) -> Result<Self> {
        let node = |name: &str| m.node(name).with_context(|| format!("no {name} in {}", m.file));
        let mut f = Find {
            hip: node("WAIST")?,
            head: node("HEAD")?,
            feet: ["LFOOT1", "RFOOT1", "LFOOT2", "RFOOT2"].iter().filter_map(|n| m.node(n)).collect(),
            limbs: [node("LHANDROT")?, node("RHANDROT")?, node("LFOOT1")?, node("RFOOT1")?],
            tall: 1.,
            legs: 1.,
            m,
            common,
        };
        // A body made of two fighters' motions has its own set second.
        let own = |f: &Find, set: &str| -> Vec<usize> {
            let set = |n: &String| n.rsplit_once(' ').is_some_and(|n| n.0 == set);
            (0..f.m.names.len()).filter(|i| set(&f.m.names[*i])).collect()
        };
        let mut clips = own(&f, "Main");
        if clips.len() < 60 {
            clips = own(&f, "Main 2");
        }
        ensure!(!clips.is_empty(), "no motions in {}", f.m.file);
        let stand = f.own(clips[0])?;
        f.tall = f.world(clips[0], 0.)?[f.head].y;
        let stance = f.world(clips[0], 0.)?;
        let first = f.m.adopt(f.common, "Common Main 000")?;
        f.legs = f.share(first)?;
        let mut kit = Kit { tall: f.tall, stand, ..Default::default() };

        let mut found: Vec<Motion> = vec![];
        for &clip in &clips[1..] {
            let ticks = f.m.secs(clip)? * TICKS;
            if !(20. ..150.).contains(&ticks) {
                continue;
            }
            let motion = f.own(clip)?;
            if motion.sunk > 0.1 {
                continue;
            }
            let (start, end) = (motion.root(0), motion.root(motion.ticks));
            let last = f.world(clip, f32::MAX)?;
            let up = (last[f.hip].y - stance[f.hip].y).abs() < 0.3 * f.tall;
            // The long ones that stay on the spot are poses. A fist no farther than in the stance strikes nothing.
            if motion.ticks == 119 && up && start.distance(end) < 0.2 && kit.pose.ticks == 0 {
                kit.pose = motion;
            } else if motion.ticks < 76
                && up
                && (end - start).x.abs() < 0.5
                && (-0.2..1.8).contains(&(end - start).y)
                && motion.strike.is_some_and(|s| s.reach > 0.4 * f.tall && (6..=40).contains(&s.tick))
            {
                found.push(motion);
            }
        }
        found.sort_by_key(|m| m.strike.map(|s| s.tick)); // the quickest first
        for (button, strikes) in kit.strikes.iter_mut().enumerate() {
            for (way, level) in LEVELS.into_iter().enumerate() {
                let of = |m: &&Motion, limb: usize| m.strike.is_some_and(|s| s.limb == limb);
                let at = |m: &&Motion| m.strike.is_some_and(|s| s.level() == level);
                // The button's limb at this height, any height, the other side's limb, whatever there is.
                let pick = (found.iter().find(|m| of(m, button) && at(m)))
                    .or_else(|| found.iter().filter(|m| of(m, button)).nth(way))
                    .or_else(|| found.iter().find(|m| of(m, button)))
                    .or_else(|| found.iter().find(|m| of(m, button ^ 1) && at(m)))
                    .or_else(|| found.iter().find(|m| of(m, button ^ 1)))
                    .or_else(|| found.first());
                strikes[way] = pick.with_context(|| format!("no strikes in {}", f.m.file))?.clone();
            }
        }

        // The common set has no names either: these slots were told by watching them.
        let [step, back, left, right] = [f.shared(2)?, f.shared(3)?, f.shared(6)?, f.shared(7)?];
        kit.walk = [step.driven(1.7), back.driven(-1.7), left, right, f.shared(9)?.driven(7.)];
        kit.blast = kit.strikes[1][0].clone();
        kit.guard = [f.shared(1)?, f.shared(45)?];
        kit.block = [f.shared(42)?, f.shared(43)?, f.shared(45)?];
        kit.hurt = [f.shared(70)?, f.shared(71)?, f.shared(78)?];
        kit.stagger = [f.shared(94)?, f.shared(95)?, f.shared(96)?];
        kit.fall = [f.shared(144)?, f.shared(143)?, f.shared(150)?];
        kit.down = [f.shared(145)?, f.shared(153)?];
        kit.rise = [f.shared(146)?, f.shared(154)?];
        if kit.pose.ticks == 0 {
            kit.pose = kit.stand.clone();
        }
        Ok(kit)
    }
}
