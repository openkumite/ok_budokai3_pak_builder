//! The arena and the fighters in all their forms, their energy, and the camera on them.
use crate::{
    Arena, Look,
    fight::{Act, Fight, Impact, Phase, Player, Shot},
    model::{Model, SCALE},
    moves::{Kit, Move},
};
use anyhow::{Context, Result, ensure};
use glam::{Mat4, Vec2, Vec3};
use kumite_sdk::scene::{self, Filter, Light, Scene, Shadow, Vertex};
use std::sync::Arc;

const SPARK: u32 = 90_000; // its texture, past the models' numbers
const BLEND: f32 = 6.;
/// The energy's pictures, in cells of a sheet of 4 x 4.
const CELL: u32 = 64;
const SHEET: [(&str, [u32; 4], bool); 13] = [
    ("ball", [0, 0, 1, 1], false),
    ("ball_red", [1, 0, 1, 1], false),
    ("ball_green", [2, 0, 1, 1], false),
    ("ball_pink", [3, 0, 1, 1], false),
    ("beam", [0, 1, 1, 1], false),
    ("beam_red", [1, 1, 1, 1], false),
    ("beam_green", [2, 1, 1, 1], false),
    ("beam_pink", [3, 1, 1, 1], false),
    ("glow", [0, 2, 1, 1], false),
    ("ring", [1, 2, 1, 1], false),
    ("aura", [2, 2, 1, 1], false),
    ("smoke", [3, 2, 1, 1], true),
    ("spark", [0, 3, 1, 1], false),
];
const BEAM: usize = 4;
const GLOW: usize = 8;
const RING: usize = 9;
const AURA: usize = 10;
const SPARKS: usize = 12;

/// A fighter's nodes as last shown, blended into the next motion.
#[derive(Clone, Default)]
pub struct Last {
    serial: u32,
    form: usize,
    pub from: Vec<Mat4>,
    pub shown: Vec<Mat4>,
}

pub struct Actor {
    pub forms: Vec<Model>,
    pub kit: Option<Arc<Kit>>,
    /// Which one of the four colours of energy it has.
    color: usize,
    last: Last,
}

/// Half of what the camera sees upwards, a metre away.
const TAN: f32 = 0.31;

impl Actor {
    /// The middle of the body as last shown: in a crouch the hip is far behind it.
    fn middle(&self) -> Option<Vec2> {
        let form = self.forms.get(self.last.form)?;
        let mut sum = Vec2::ZERO;
        for name in ["HEAD", "WAIST", "LFOOT1", "RFOOT1"] {
            let at = self.last.shown.get(form.node(name)?)?.w_axis;
            sum += Vec2::new(at.x, at.z) / 4.;
        }
        Some(sum)
    }
}

#[derive(Default)]
pub struct View {
    arena: Option<Model>,
    /// The motions every fighter shares.
    pub common: Option<Model>,
    pub actors: Vec<Actor>,
    /// Middle, gap, eased.
    camera: Option<(Vec3, f32, f32)>,
}

fn on(p: Vec2, y: f32) -> Vec3 {
    Vec3::new(p.x, y, p.y)
}
pub fn energy(name: &str) -> usize {
    match name {
        n if ["Buu", "Dabura", "Android 18"].iter().any(|k| n.contains(k)) => 3,
        "Piccolo" | "Broly" | "Cell" | "Android 17" | "Saibaman" | "Cell Jr." => 2,
        "Frieza" | "Cooler" | "Captain Ginyu" | "Recoome" | "Omega Shenron" | "Android 16" | "Raditz" => 1,
        _ => 0,
    }
}

/// Lit pictures, two triangles each, in one list.
pub struct Lights {
    pub points: Vec<Vertex>,
    out: Vec3,
    right: Vec3,
    up: Vec3,
}
impl Lights {
    pub fn new(eye: Vec3, aim: Vec3) -> Self {
        let out = (eye - aim).normalize_or(Vec3::Z);
        let right = Vec3::Y.cross(out).normalize_or(Vec3::X);
        Self { points: vec![], out, right, up: out.cross(right) }
    }
    fn quad(&mut self, picture: usize, corners: [Vec3; 4], color: Vec3) {
        let [x, y, w, h] = SHEET[picture].1.map(|c| c as f32 / 4.);
        let e = 0.6 / 256.;
        let uv = [[x + e, y + h - e], [x + w - e, y + h - e], [x + w - e, y + e], [x + e, y + e]];
        let v = |k: usize| Vertex {
            pos: corners[k].into(),
            uv: uv[k],
            color: color.extend(1.).into(),
            ..Default::default()
        };
        self.points.extend([v(0), v(1), v(2), v(0), v(2), v(3)]);
    }
    /// One that faces the camera.
    fn face(&mut self, picture: usize, at: Vec3, [w, h]: [f32; 2], color: Vec3) {
        let (r, u, at) = (self.right * w, self.up * h, at + self.out * 0.35);
        self.quad(picture, [at - r - u, at + r - u, at + r + u, at - r + u], color);
    }
    fn beam(&mut self, picture: usize, from: Vec3, to: Vec3, size: f32, color: Vec3) {
        let along = to - from;
        let side = along.cross(self.out).normalize_or(self.up) * size;
        let near = self.out * 0.3;
        self.quad(picture, [from - side, to - side, to + side, from + side].map(|p| p + near), color);
    }
}

/// Every node of a fighter in the form and the motion they are in, blended from the one before. Gives the form.
pub fn pose(forms: &mut [Model], last: &mut Last, p: &Player, m: &Move, place: Mat4) -> Result<usize> {
    let form = p.form.min(forms.len().saturating_sub(1));
    let (first, later) = forms.split_first_mut().context("no fighter")?;
    let (model, clip) = match form.checked_sub(1).and_then(|k| later.get_mut(k)) {
        Some(model) => {
            let clip = model.same(first, m.clip)?;
            (model, clip)
        }
        None => (first, m.clip),
    };
    let mut world = model.world(place, &[(clip, p.frame.min(m.ticks) / 60.)])?;
    if last.serial != p.serial || last.form != form {
        // Another form has other nodes: nothing to blend from.
        let from = std::mem::take(&mut last.shown);
        last.from = if last.form == form { from } else { vec![] };
        (last.serial, last.form) = (p.serial, form);
    }
    let mix = (p.frame + 1.) / BLEND;
    if mix < 1. {
        for (w, from) in world.iter_mut().zip(&last.from) {
            *w = *from * (1. - mix) + *w * mix;
        }
    }
    last.shown = world;
    Ok(form)
}

/// The pictures of energy as they are added to what is behind: what is not covered is dark. `read` gives a file of the pack.
pub fn sheet(read: &dyn Fn(&str) -> Result<Vec<u8>>) -> Result<image::RgbaImage> {
    let mut sheet = image::RgbaImage::new(CELL * 4, CELL * 4);
    for (name, [x, y, ..], quarter) in SHEET {
        let mut png = crate::png(&read(&format!("pictures/{name}.png"))?)?;
        if quarter || name == "spark" {
            let part = if quarter { 2 } else { 4 };
            png = image::imageops::crop_imm(&png, 0, 0, png.width() / part, png.height() / part).to_image();
        }
        let png = image::imageops::resize(&png, CELL, CELL, image::imageops::FilterType::Triangle);
        for (px, py, p) in png.enumerate_pixels() {
            let c = p.0.map(|c| (u32::from(c) * u32::from(p.0[3]) / 255) as u8);
            sheet.put_pixel(x * CELL + px, y * CELL + py, image::Rgba([c[0], c[1], c[2], p.0[3]]));
        }
    }
    Ok(sheet)
}

impl View {
    pub fn open() -> Result<Self> {
        let sheet = sheet(&crate::read)?;
        ensure!(scene::material(SPARK, [CELL * 4; 2], Filter::Smooth, &sheet), "sparks refused");
        Ok(Self::default())
    }
    /// Reads one more form of a seat's fighter, `false` once all are there.
    pub fn load(&mut self, seat: usize, name: &str, look: &Look) -> Result<bool> {
        while self.actors.len() <= seat {
            self.actors.push(Actor { forms: vec![], kit: None, color: 0, last: Last::default() });
        }
        let actor = &mut self.actors[seat];
        if actor.forms.first().is_some_and(|m| m.file != look.file) {
            (actor.forms, actor.kit) = (vec![], None); // first: its meshes leave the engine
        }
        actor.color = energy(name);
        (actor.last, self.camera) = (Last::default(), None);
        let k = actor.forms.len();
        let Some(form) = look.forms.get(k) else { return Ok(false) };
        actor.forms.push(Model::load(&form.file, 1 + (seat * 8 + k) as u32, true)?);
        Ok(true)
    }
    pub fn stage(&mut self, arena: &Arena) -> Result<()> {
        if self.arena.as_ref().is_none_or(|m| m.file != arena.file) {
            self.arena = None;
            self.arena = Some(Model::load(&arena.file, 0, false)?);
        }
        Ok(())
    }
    /// How far a fighter was last shown from where the rules have them.
    #[cfg(test)]
    pub fn astray(&self, seat: usize, p: &Player) -> f32 {
        let a = &self.actors[seat];
        let hip = a.last.shown[a.forms[a.last.form].node("WAIST").unwrap()].w_axis;
        Vec2::new(hip.x, hip.z).distance(p.pos)
    }
    pub fn names(&self) -> &[String] {
        self.actors.first().and_then(|a| a.forms.first()).map_or(&[], |m| &m.names)
    }

    fn fighter(&mut self, i: usize, p: &Player, kit: &Kit) -> Result<()> {
        let actor = &mut self.actors[i];
        let m = kit.get(p.id);
        let base = p.pos - crate::fight::turned(m.root(p.frame), p.turn);
        let place = Mat4::from_translation(on(base, p.y))
            * Mat4::from_rotation_y(p.turn)
            * Mat4::from_scale(Vec3::splat(SCALE));
        let form = pose(&mut actor.forms, &mut actor.last, p, m, place)?;
        actor.forms[form].show(&actor.last.shown)
    }

    fn scene(&self, eye: Vec3, aim: Vec3, fov: f32, actors: &[(Vec2, usize)]) -> Scene {
        let mut s = Scene::new(eye.into(), aim.into(), fov);
        s.clip = [0.1, 1500.];
        s.background = Some([120, 160, 170]); // seen in the gap between a floor and its sky
        s.ambient = [0.66, 0.66, 0.7];
        s.fill = [0.1, 0.1, 0.1];
        let toward = [0.3, 0.85, 0.42];
        s.lights[0] = Light { toward, color: [0.55, 0.51, 0.46] };
        s.lights[1] = Light { toward: [-0.6, 0.4, -0.66], color: [0.24, 0.27, 0.36] };
        if let Some((first, rest)) = actors.split_first() {
            // The two farthest apart hold all the others between them.
            let far = rest.iter().max_by(|a, b| a.0.distance(first.0).total_cmp(&b.0.distance(first.0)));
            let b = far.unwrap_or(first).0;
            s.shadow =
                Some(Shadow { toward, floor: 0., alpha: 0.55, around: [on(first.0, 0.).into(), on(b, 0.).into()] });
        }
        let shown = actors.iter().enumerate().filter_map(|(i, (_, form))| self.actors.get(i)?.forms.get(*form));
        s.meshes = self.arena.iter().chain(shown).flat_map(|m| m.meshes()).collect();
        s
    }

    pub fn battle(&mut self, f: &Fight, aspect: f32) -> Result<()> {
        for (i, p) in f.players.iter().enumerate() {
            self.fighter(i, p, &f.kits[i])?;
        }
        let list = || f.players.iter().filter(|p| p.hp > 0 || f.players.len() == 2);
        let across = f.right;
        // Between the outermost, as the camera sees them.
        let ends = |axis: Vec2| {
            let at = list().map(|p| p.pos.dot(axis));
            let (a, b) = (at.clone().fold(f32::MAX, f32::min), at.fold(f32::MIN, f32::max));
            if a <= b { (a, b) } else { (0., 0.) }
        };
        let deep = across.perp();
        let ((a, b), (near, far)) = (ends(across), ends(deep));
        let high = list().map(|p| p.y).fold(0., f32::max);
        let low = list().map(|p| p.y).fold(high, f32::min);
        let now = on(across * (a + b) / 2. + deep * (near + far) / 2., (high + low) / 2.);
        // So far off that each fits across and upwards, also who is nearer to the camera than the middle.
        let away = list().map(|p| {
            let from = p.pos - Vec2::new(now.x, now.z);
            let half = ((from.dot(across).abs() + 0.95) / aspect).max(1.3).max((high - low) / 2. + 1.2);
            from.dot(deep) + half / TAN
        });
        let away = away.fold(1.3 / TAN, f32::max);
        // From higher up, the deeper they stand.
        let rise = 0.35 + (far - near) * 0.22;
        let (mid, away, rise) = match self.camera {
            Some((mid, was, up)) if !matches!(f.phase, Phase::Ready(0) | Phase::Intro(0)) => {
                let quick = if away > was { 0.16 } else { 0.06 };
                (mid.lerp(now, 0.14), was + (away - was) * quick, up + (rise - up) * 0.06)
            }
            _ => (now, away, rise),
        };
        self.camera = Some((mid, away, rise));
        let aim = mid + Vec3::Y * 1.12;
        let mut eye = aim + on(deep * away, rise);
        // Closer, and from below, on an ultimate.
        if let Some((by, _, n)) = f.ultimate {
            let k = (n as f32 / 20.).min(1.);
            let turn = Vec2::from_angle(0.5 * (n as f32 * 0.03).sin());
            let p = &f.players[by];
            eye = eye.lerp(on(p.pos + turn.rotate(deep) * 3.1, p.y + 0.9), k);
        }
        eye.y = eye.y.max(0.25);
        let at: Vec<(Vec2, usize)> = (f.players.iter().zip(&self.actors))
            .map(|(p, a)| (p.pos, p.form.min(a.forms.len().saturating_sub(1))))
            .collect();
        let mut s = self.scene(eye, aim, 2. * TAN.atan(), &at);
        let mut l = Lights::new(eye, aim);
        for (p, (actor, kit)) in f.players.iter().zip(self.actors.iter().zip(&f.kits)) {
            auras(&mut l, p, actor.color, actor.middle().unwrap_or(p.pos), kit, f.ticks);
        }
        for shot in &f.shots {
            energies(&mut l, shot, self.actors.get(shot.owner).map_or(0, |a| a.color), f.ticks);
        }
        for hit in &f.impacts {
            let (color, fade) = impact(&mut l, hit);
            if hit.age < 6 {
                s.flash = Some(((color * fade * 1.2).into(), hit.at.into()));
            }
        }
        if !l.points.is_empty() {
            s.sparks = Some((SPARK, bytemuck::cast_slice(&l.points).to_vec()));
        }
        scene::show(Some(s));
        Ok(())
    }

    /// The first fighter at a clip's time, seen from around.
    pub fn show(&mut self, clip: (usize, f32), yaw: f32, far: f32) -> Result<()> {
        let m = self.actors.first_mut().and_then(|a| a.forms.first_mut()).context("no fighter")?;
        let world = m.world(Mat4::from_scale(Vec3::splat(SCALE)), &[clip])?;
        let hip = world[m.node("WAIST").context("no hip")?].w_axis;
        let at = Vec2::new(hip.x, hip.z);
        m.show(&world)?;
        let eye = on(at + Vec2::from_angle(yaw) * far, 1.5);
        scene::show(Some(self.scene(eye, on(at, 1.), 0.64, &[(at, 0)])));
        Ok(())
    }
}

const COLORS: [Vec3; 4] =
    [Vec3::new(0.35, 0.65, 1.), Vec3::new(1., 0.35, 0.3), Vec3::new(0.45, 1., 0.3), Vec3::new(1., 0.45, 0.9)];

/// The flames around one who powers up, is in hyper mode, or lets go of a death move.
/// `color`: of [`energy`]; `mid`: of the body.
pub fn auras(l: &mut Lights, p: &Player, color: usize, mid: Vec2, kit: &Kit, ticks: u32) {
    let change = matches!(p.act, Act::Change(_));
    let light = if p.hyper {
        Vec3::new(1., 0.3, 0.15)
    } else if change || p.form > 0 && p.act == Act::Charge {
        Vec3::new(1., 0.85, 0.3)
    } else {
        COLORS[color]
    };
    let strength = match p.act {
        _ if change => 0.9,
        Act::Charge => 0.75,
        _ if p.hyper => 0.55,
        Act::Dash(_) | Act::Chase => 0.4,
        _ => 0.,
    };
    if strength > 0. {
        for k in 0..3u32 {
            let t = ((ticks + k * 6) % 18) as f32 / 18.;
            // Wider than the body, and on the ground.
            let (wide, high) = (kit.tall * (0.7 + 0.2 * t), kit.tall * (0.66 + 0.2 * t));
            // Behind the body, not over it.
            let at = on(mid, p.y + high + 0.06 * t) - l.out * 0.75;
            l.face(AURA, at, [wide, high], light * strength * (1. - t));
        }
    }
    let m = kit.get(p.id);
    let death = p.command(kit).is_some_and(|c| c.is(crate::moves::Command::DEATH));
    if p.act == Act::Attack && death && m.strikes.is_empty() && p.frame < m.fire {
        // The energy gathers in the hands.
        let grow = p.frame / m.fire.max(1.);
        l.face(color, p.hands(m, kit), [0.12 + 0.34 * grow; 2], Vec3::splat(0.6 + 0.4 * grow));
    }
}
pub fn energies(l: &mut Lights, shot: &Shot, color: usize, ticks: u32) {
    let beat = 1. + 0.12 * (ticks as f32 * 0.9).sin();
    let size = shot.size * beat;
    if shot.beam {
        l.beam(BEAM + color, shot.from, shot.at, size * 0.8, Vec3::ONE);
        l.face(color, shot.from, [size; 2], Vec3::ONE);
        l.face(color, shot.at, [size * 1.7; 2], Vec3::ONE);
        l.face(GLOW, shot.at, [size * 0.9; 2], Vec3::splat(0.8));
    } else {
        l.beam(BEAM + color, shot.at - shot.way * 3., shot.at, size * 0.6, Vec3::splat(0.6));
        l.face(color, shot.at, [size * 1.5; 2], Vec3::ONE);
        l.face(GLOW, shot.at, [size * 0.8; 2], Vec3::splat(0.7));
    }
}
/// Gives its colour, and how much of it is left.
pub fn impact(l: &mut Lights, hit: &Impact) -> (Vec3, f32) {
    let color = if hit.blocked { Vec3::new(0.35, 0.55, 1.) } else { Vec3::new(1., 0.85, 0.5) };
    let t = hit.age as f32 / 18.;
    let size = if hit.heavy { 0.5 } else { 0.3 };
    let fade = (1. - t) * (1. - t);
    l.face(GLOW, hit.at, [size * (0.7 + t * 0.4); 2], color * fade * 0.7);
    l.face(RING, hit.at, [size * (0.4 + t * 2.2); 2], color * fade);
    if hit.heavy {
        l.face(SPARKS, hit.at, [size * (0.8 + t); 2], color * fade);
    }
    (color, fade)
}
