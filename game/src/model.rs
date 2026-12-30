//! The converter's GLBs: fighters, posed on the CPU by four weighted joints a vertex, and arenas, drawn at rest.
//! Their units are the disc's; the place a model is shown at brings them to metres.
use anyhow::{Context, Result, ensure};
use glam::{Mat4, Quat, Vec3};
use gltf::{Gltf, animation::util::ReadOutputs, material::AlphaMode};
use kumite_sdk::scene::{self, Filter, Surface, Vertex};
use std::collections::HashMap;

#[derive(Clone, Copy)]
struct Local {
    t: Vec3,
    r: Quat,
    s: Vec3,
}

impl Local {
    fn set(&mut self, times: &[f32], keys: &Keys, time: f32) {
        let j = times.partition_point(|t| *t <= time).min(times.len() - 1);
        let i = j.saturating_sub(1);
        let f = if i == j { 0. } else { ((time - times[i]) / (times[j] - times[i])).clamp(0., 1.) };
        match keys {
            Keys::Move(k) => self.t = k[i].lerp(k[j], f),
            Keys::Scale(k) => self.s = k[i].lerp(k[j], f),
            Keys::Turn(k) => self.r = k[i].lerp(k[j], f),
        }
    }
}

#[derive(Clone)]
enum Keys {
    Move(Vec<Vec3>),
    Turn(Vec<Quat>),
    Scale(Vec<Vec3>),
}

struct Clip(Vec<(usize, Vec<f32>, Keys)>);

/// A mesh of the file.
pub struct Piece {
    /// Its picture's number, for [`Model::picture`].
    pub picture: (Option<usize>, bool),
    pub surface: Surface,
    pub node: usize,
    pub skin: usize,
    /// Bind pose, and each vertex's joints and weights: none in an arena.
    pub points: Vec<Vertex>,
    pub joints: Vec<[(usize, f32); 4]>,
    pub indices: Vec<u32>,
}

struct Part {
    mesh: u32,
    skin: usize,
    /// Bind pose, and each vertex's joints and weights.
    points: Vec<Vertex>,
    joints: Vec<[(usize, f32); 4]>,
    posed: Vec<Vertex>,
}

/// Its nodes, clips and what it shows. The clips are read as they are first used: a fighter has about 150.
pub struct Model {
    pub file: String,
    glb: Gltf,
    blob: Vec<u8>,
    rest: Vec<Local>,
    order: Vec<(usize, Option<usize>)>,
    /// Of each joint its node and what takes a vertex to it.
    pub skins: Vec<Vec<(usize, Mat4)>>,
    /// Clip names in the file's order, then the adopted.
    pub names: Vec<String>,
    clips: HashMap<usize, (Clip, f32)>,
    /// How each clip's way of the hip was changed.
    fitted: HashMap<usize, f32>,
    /// Another form's clips by this one's numbers.
    same: HashMap<usize, usize>,
    materials: Vec<u32>,
    parts: Vec<Part>,
}

impl Drop for Model {
    fn drop(&mut self) {
        for p in &self.parts {
            scene::mesh(p.mesh, 0, Surface::Scenery, false, &[], &[]);
        }
        for &id in &self.materials {
            scene::material(id, [0; 2], Filter::Smooth, &[]);
        }
    }
}

const SLOT: u32 = 1000; // mesh and texture numbers of one model

/// The disc's units in metres, by the fighters' height.
pub const SCALE: f32 = 0.115;

/// A bone without its fighter's prefix: XGOK_BODY, GOK_BODY and XBGH_BODY_1 are all BODY.
fn bone(name: &str) -> &str {
    let name = name.split_once('_').map_or(name, |n| n.1);
    if name.starts_with("BODY_") { "BODY" } else { name }
}

impl Model {
    /// Its nodes and clips, with nothing to show.
    pub fn motions(file: &str) -> Result<Self> {
        Self::open(file, &crate::read(file)?)
    }
    pub fn open(file: &str, bytes: &[u8]) -> Result<Self> {
        let glb = Gltf::from_slice(bytes).with_context(|| file.to_owned())?;
        let mut m = Self {
            file: file.to_owned(),
            blob: glb.blob.clone().context("no GLB data")?,
            rest: vec![],
            order: vec![],
            skins: vec![],
            names: glb.animations().map(|a| a.name().unwrap_or_default().to_owned()).collect(),
            clips: HashMap::new(),
            fitted: HashMap::new(),
            same: HashMap::new(),
            materials: vec![],
            parts: vec![],
            glb,
        };
        m.skeleton()?;
        Ok(m)
    }
    /// A fighter (`moves`) or an arena.
    pub fn load(file: &str, slot: u32, moves: bool) -> Result<Self> {
        let mut m = Self::motions(file)?;
        m.surfaces(slot * SLOT, moves)?;
        ensure!(!m.parts.is_empty(), "{file} has nothing to show");
        Ok(m)
    }

    fn skeleton(&mut self) -> Result<()> {
        let mut parents = vec![None; self.glb.nodes().len()];
        for node in self.glb.nodes() {
            let (t, r, s) = node.transform().decomposed();
            self.rest.push(Local { t: t.into(), r: Quat::from_array(r), s: s.into() });
            for child in node.children() {
                parents[child.index()] = Some(node.index());
            }
        }
        let mut open: Vec<usize> = (0..parents.len()).filter(|&i| parents[i].is_none()).collect();
        while let Some(i) = open.pop() {
            self.order.push((i, parents[i]));
            open.extend(
                self.glb.nodes().nth(i).into_iter().flat_map(|n| n.children().map(|c| c.index()).collect::<Vec<_>>()),
            );
        }
        for skin in self.glb.skins() {
            let binds = skin.reader(|_| Some(&self.blob)).read_inverse_bind_matrices().context("no bind pose")?;
            self.skins.push(skin.joints().zip(binds).map(|(n, m)| (n.index(), Mat4::from_cols_array_2d(&m))).collect());
        }
        Ok(())
    }

    /// `key`: of a [`Piece`].
    pub fn picture(&self, (picture, opaque): (Option<usize>, bool)) -> Result<image::RgbaImage> {
        let mut png = match picture.and_then(|n| self.glb.images().nth(n)).map(|p| p.source()) {
            Some(gltf::image::Source::View { view, .. }) => {
                crate::png(self.blob.get(view.offset()..view.offset() + view.length()).context("texture range")?)?
            }
            _ => image::RgbaImage::from_pixel(1, 1, image::Rgba([255; 4])),
        };
        if opaque {
            png.pixels_mut().for_each(|p| p.0[3] = 255); // the disc's alpha means nothing there
        }
        Ok(png)
    }
    /// What a fighter (`moves`) or an arena is made of.
    pub fn pieces(&mut self, moves: bool) -> Result<Vec<Piece>> {
        let mut out = vec![];
        for node in self.glb.nodes() {
            let Some(mesh) = node.mesh() else { continue };
            for prim in mesh.primitives() {
                let read = prim.reader(|_| Some(&self.blob));
                let look = prim.material();
                let picture = look.pbr_metallic_roughness().base_color_texture().map(|t| t.texture().source().index());
                let additive = look.extras().as_ref().is_some_and(|e| e.get().contains("additive"));
                let surface = match look.alpha_mode() {
                    _ if additive => Surface::Additive,
                    AlphaMode::Blend => Surface::Translucent,
                    _ if moves => Surface::Actor,
                    _ => Surface::Scenery,
                };
                let material = match surface {
                    Surface::Actor => [0., 1., 0., 1.], // the highlights are in the disc's textures
                    Surface::Translucent | Surface::Additive => [1.; 4],
                    _ => [0.; 4],
                };
                let tint = look.pbr_metallic_roughness().base_color_factor();
                let mut colors = read.read_colors(0).map(|c| c.into_rgba_f32());
                let mut normals = read.read_normals();
                let mut uvs = read.read_tex_coords(0).map(|u| u.into_f32());
                let mut points = vec![];
                for pos in read.read_positions().context("no positions")? {
                    let [r, g, b, a] = colors.as_mut().and_then(Iterator::next).unwrap_or([1.; 4]);
                    let [x, y, z] = normals.as_mut().and_then(Iterator::next).unwrap_or([0., 1., 0.]);
                    points.push(Vertex {
                        pos,
                        uv: uvs.as_mut().and_then(Iterator::next).unwrap_or_default(),
                        color: [
                            r.powf(1. / 2.2) * tint[0],
                            g.powf(1. / 2.2) * tint[1],
                            b.powf(1. / 2.2) * tint[2],
                            a * tint[3],
                        ],
                        material,
                        normal: [x, y, z, 0.],
                    });
                }
                let mut joints = vec![];
                if let (Some(skin), Some(j), Some(w)) = (node.skin(), read.read_joints(0), read.read_weights(0)) {
                    let count = self.skins[skin.index()].len();
                    for (j, w) in j.into_u16().zip(w.into_f32()) {
                        joints.push([0, 1, 2, 3].map(|k| (usize::from(j[k]), w[k])));
                    }
                    ensure!(
                        joints.len() == points.len() && joints.iter().flatten().all(|j| j.0 < count),
                        "broken skin"
                    );
                }
                let mut skin = node.skin().map_or(0, |s| s.index());
                if moves && joints.is_empty() {
                    // Heads and hands hang on one bone each.
                    skin = self.skins.len();
                    self.skins.push(vec![(node.index(), Mat4::IDENTITY)]);
                    joints = vec![[(0, 1.), (0, 0.), (0, 0.), (0, 0.)]; points.len()];
                }
                let picture = (picture, look.alpha_mode() == AlphaMode::Opaque);
                let indices = read.read_indices().context("no triangles")?.into_u32().collect();
                out.push(Piece { picture, surface, node: node.index(), skin, points, joints, indices });
            }
        }
        Ok(out)
    }

    fn surfaces(&mut self, base: u32, moves: bool) -> Result<()> {
        // shortcut: arenas stand still, until their clips are played.
        let world = self.world(Mat4::from_scale(Vec3::splat(SCALE)), &[])?;
        let mut textures = HashMap::new();
        for p in self.pieces(moves)? {
            if !textures.contains_key(&p.picture) {
                let id = base + textures.len() as u32;
                let png = self.picture(p.picture)?;
                ensure!(scene::material(id, [png.width(), png.height()], Filter::Smooth, &png), "texture refused");
                self.materials.push(id);
                textures.insert(p.picture, id);
            }
            let Piece { skin, points, joints, .. } = p;
            let mut part = Part { mesh: base + self.parts.len() as u32, skin, posed: points.clone(), points, joints };
            if part.joints.is_empty() {
                for v in &mut part.posed {
                    v.pos = world[p.node].transform_point3(v.pos.into()).into();
                }
            } else {
                part.pose(&self.skins, &world);
            }
            let texture = textures[&p.picture];
            ensure!(scene::mesh(part.mesh, texture, p.surface, moves, &part.posed, &p.indices), "mesh refused");
            self.parts.push(part);
        }
        Ok(())
    }

    pub fn meshes(&self) -> impl Iterator<Item = u32> + '_ {
        self.parts.iter().map(|p| p.mesh)
    }

    /// Each node's parent.
    pub fn parents(&self) -> Vec<Option<usize>> {
        let mut out = vec![None; self.order.len()];
        self.order.iter().for_each(|o| out[o.0] = o.1);
        out
    }
    /// The node of this bone.
    pub fn node(&self, name: &str) -> Option<usize> {
        self.glb.nodes().position(|n| n.name().is_some_and(|n| bone(n) == name))
    }
    pub fn index(&self, clip: &str) -> Option<usize> {
        self.names.iter().position(|n| n == clip)
    }

    fn clip(&mut self, i: usize) -> Result<&(Clip, f32)> {
        if !self.clips.contains_key(&i) {
            let clip = self.glb.animations().nth(i).context("no such clip")?;
            let (mut tracks, mut secs) = (vec![], 0f32);
            for c in clip.channels() {
                let read = c.reader(|_| Some(&self.blob));
                let times: Vec<f32> = read.read_inputs().context("no times")?.collect();
                let keys = match read.read_outputs().context("no keys")? {
                    ReadOutputs::Translations(v) => Keys::Move(v.map(Vec3::from).collect()),
                    ReadOutputs::Rotations(v) => Keys::Turn(v.into_f32().map(Quat::from_array).collect()),
                    ReadOutputs::Scales(v) => Keys::Scale(v.map(Vec3::from).collect()),
                    ReadOutputs::MorphTargetWeights(_) => continue,
                };
                let count = match &keys {
                    Keys::Move(k) | Keys::Scale(k) => k.len(),
                    Keys::Turn(k) => k.len(),
                };
                ensure!(count == times.len() && count > 0, "broken clip");
                secs = secs.max(times[count - 1]);
                tracks.push((c.target().node().index(), times, keys));
            }
            self.clips.insert(i, (Clip(tracks), secs));
        }
        self.clips.get(&i).context("no such clip")
    }

    /// Takes a clip of another fighter's, its bones found by name, and gives its number here.
    pub fn adopt(&mut self, from: &mut Model, name: &str) -> Result<usize> {
        if let Some(have) = self.index(name) {
            return Ok(have);
        }
        let clip = from.index(name).with_context(|| format!("no {name} in {}", from.file))?;
        let there: Vec<Option<usize>> = from.glb.nodes().map(|n| self.node(bone(n.name()?))).collect();
        let hip = self.node("WAIST");
        let (Clip(tracks), secs) = from.clip(clip)?;
        // Limbs keep their own lengths.
        let keep = |node: Option<usize>, keys: &Keys| node.filter(|n| matches!(keys, Keys::Turn(_)) || Some(*n) == hip);
        let tracks = tracks.iter().filter_map(|(n, t, k)| Some((keep(there[*n], k)?, t.clone(), k.clone()))).collect();
        self.clips.insert(self.names.len(), (Clip(tracks), *secs));
        self.names.push(name.to_owned());
        Ok(self.names.len() - 1)
    }
    /// The clip that is `clip` in an earlier form of the same fighter.
    pub fn same(&mut self, first: &mut Model, clip: usize) -> Result<usize> {
        if let Some(have) = self.same.get(&clip) {
            return Ok(*have);
        }
        let name = first.names.get(clip).context("no such clip")?.clone();
        let own = self.index(&name);
        let here = own.map_or_else(|| self.adopt(first, &name), Ok)?;
        if let (Some(_), Some(share)) = (own, first.fitted.get(&clip)) {
            self.fit(here, *share)?;
        }
        self.same.insert(clip, here);
        Ok(here)
    }
    /// Many motions were made for one body: brings the hip's way in this one to another's legs, once.
    pub fn fit(&mut self, clip: usize, share: f32) -> Result<()> {
        if self.fitted.contains_key(&clip) {
            return Ok(());
        }
        self.fitted.insert(clip, share);
        let hip = self.node("WAIST").context("no hip")?;
        self.clip(clip)?;
        for (node, _, keys) in self.clips.get_mut(&clip).into_iter().flat_map(|c| &mut c.0.0) {
            if let Keys::Move(k) = keys
                && *node == hip
            {
                k.iter_mut().for_each(|k| *k *= share);
            }
        }
        Ok(())
    }

    pub fn secs(&mut self, clip: usize) -> Result<f32> {
        Ok(self.clip(clip)?.1)
    }

    /// Where one node is in the model's own units, at a clip's time.
    pub fn place(&mut self, clip: usize, time: f32, node: usize) -> Result<Vec3> {
        let mut chain = vec![];
        let mut next = Some(node);
        while let Some(i) = next {
            chain.push(i);
            next = self.order.iter().find(|o| o.0 == i).and_then(|o| o.1);
        }
        self.clip(clip)?;
        let tracks = &self.clips[&clip].0.0;
        let mut out = Mat4::IDENTITY;
        for &i in chain.iter().rev() {
            let mut l = self.rest[i];
            tracks.iter().filter(|t| t.0 == i).for_each(|t| l.set(&t.1, &t.2, time));
            out *= Mat4::from_scale_rotation_translation(l.s, l.r, l.t);
        }
        Ok(out.w_axis.truncate())
    }

    /// Every node's place with these clips at these times, at rest without.
    pub fn world(&mut self, place: Mat4, motions: &[(usize, f32)]) -> Result<Vec<Mat4>> {
        let mut local = self.rest.clone();
        for &(clip, time) in motions {
            for (node, times, keys) in &self.clip(clip)?.0.0 {
                local[*node].set(times, keys, time);
            }
        }
        let mut world = vec![Mat4::IDENTITY; local.len()];
        for &(i, parent) in &self.order {
            let n = local[i];
            world[i] = parent.map_or(place, |p| world[p]) * Mat4::from_scale_rotation_translation(n.s, n.r, n.t);
        }
        Ok(world)
    }

    pub fn show(&mut self, world: &[Mat4]) -> Result<()> {
        for p in &mut self.parts {
            p.pose(&self.skins, world);
            ensure!(scene::mesh_move(p.mesh, &p.posed), "cannot pose {}", self.file);
        }
        Ok(())
    }
}

impl Part {
    fn pose(&mut self, skins: &[Vec<(usize, Mat4)>], world: &[Mat4]) {
        let Some(skin) = skins.get(self.skin) else { return };
        let bones: Vec<Mat4> = skin.iter().map(|(node, bind)| world[*node] * *bind).collect();
        for ((v, joints), out) in self.points.iter().zip(&self.joints).zip(&mut self.posed) {
            let m = joints.iter().filter(|j| j.1 > 0.).fold(Mat4::ZERO, |m, &(j, w)| m + bones[j] * w);
            let [x, y, z, _] = v.normal;
            out.pos = m.transform_point3(v.pos.into()).into();
            out.normal = m.transform_vector3(Vec3::new(x, y, z)).normalize_or_zero().extend(0.).into();
        }
    }
}
