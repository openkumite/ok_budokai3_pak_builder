//! Dragon Ball Z: Budokai 3 for OpenKumite: local fights with the player's own converted disc.
mod cpu;
mod fight;
mod model;
mod moves;
mod ui;
mod view;

use anyhow::{Context, Result, ensure};
use cpu::Cpu;
use fight::{Event, Fight};
use kumite_sdk::{self as sdk, Game, Input, Key, MusicFile, SoundFile, button};
use moves::Kit;
use serde::Deserialize;

const MODES: [&str; 5] = ["VS CPU", "VS PLAYER", "PRACTICE", "WATCH", "MOTION GALLERY"];
const PLAYER: usize = 1;
const PRACTICE: usize = 2;
const WATCH: usize = 3;
const GALLERY: usize = 4;
const PAUSE: [&str; 3] = ["RESUME", "SELECT FIGHTERS", "TITLE"];

#[derive(Deserialize)]
struct Index {
    format: u32,
    fighters: Vec<Fighter>,
    arenas: Vec<Arena>,
    music: Vec<String>,
}
#[derive(Deserialize)]
struct Fighter {
    name: String,
    models: Vec<Look>,
}
/// A model, with the picture the builder made of it.
#[derive(Deserialize)]
struct Look {
    file: String,
    thumb: String,
}
#[derive(Deserialize)]
struct Arena {
    name: String,
    file: String,
    thumb: String,
}

fn read(file: &str) -> Result<Vec<u8>> {
    sdk::file(&format!("assets/{file}")).with_context(|| format!("the pak has no {file}"))
}
fn png(bytes: &[u8]) -> Result<image::RgbaImage> {
    Ok(image::load_from_memory_with_format(bytes, image::ImageFormat::Png)?.into_rgba8())
}
fn cycle(i: usize, by: isize, count: usize) -> usize {
    (i as isize + by).rem_euclid(count.max(1) as isize) as usize
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Pick {
    id: usize,
    model: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Title,
    Select,
    Arena,
    /// Shown for a picture before the models are read.
    Loading,
    Battle,
    Gallery,
}

struct Budokai3 {
    index: Index,
    view: view::View,
    page: Page,
    clock: u32,
    mode: usize,
    picks: [Pick; 2],
    locked: [bool; 2],
    arena: usize,
    /// The portraits and the arena's photo in the engine's textures.
    shown: [Option<String>; 3],
    fight: Option<Fight>,
    cpu: [Cpu; 2],
    paused: Option<usize>,
    clip: usize,
    still: bool,
    yaw: f32,
    far: f32,
    song: Option<String>,
}

impl Budokai3 {
    fn open() -> Result<Self> {
        let index: Index = serde_json::from_slice(&read("index.json")?)?;
        ensure!(index.format == 1 && index.fighters.len() > 1 && !index.arenas.is_empty(), "build this pak again");
        let at = |name: &str| index.fighters.iter().position(|f| f.name == name).with_context(|| format!("no {name}"));
        let picks = [at("Goku")?, at("Vegeta")?].map(|id| Pick { id, model: 0 });
        let mut g = Self {
            index,
            view: view::View::open()?,
            page: Page::Title,
            clock: 0,
            mode: 0,
            picks,
            locked: [false; 2],
            arena: 1,
            shown: [const { None }; 3],
            fight: None,
            cpu: [Cpu::new(7), Cpu::new(40503)],
            paused: None,
            clip: 0,
            still: false,
            yaw: 1.,
            far: 4.,
            song: None,
        };
        g.picture(ui::TITLE, "pictures/title.png")?;
        g.picture(ui::MENU, "pictures/menu.png")?;
        // The common motions are in the file of the disc's first Goku.
        let common = &g.look(0).file;
        g.view.common = Some(model::Model::motions(common)?);
        sdk::touch_menu(true);
        g.music();
        Ok(g)
    }
    fn picture(&self, texture: u32, file: &str) -> Result<()> {
        let png = png(&read(file)?)?;
        ensure!(sdk::texture(texture, [png.width(), png.height()], true, &png), "{file} refused");
        Ok(())
    }
    fn fighter(&self, side: usize) -> &Fighter {
        &self.index.fighters[self.picks[side].id]
    }
    fn look(&self, side: usize) -> &Look {
        &self.fighter(side).models[self.picks[side].model]
    }
    /// Keeps the menu's pictures on the current picks.
    fn pictures(&mut self) -> Result<()> {
        let wants = [&self.look(0).thumb, &self.look(1).thumb, &self.index.arenas[self.arena].thumb].map(Clone::clone);
        for (i, want) in wants.into_iter().enumerate() {
            if self.shown[i].as_ref() != Some(&want) {
                self.picture(ui::PICKS + i as u32, &want)?;
                self.shown[i] = Some(want);
            }
        }
        Ok(())
    }
    fn music(&mut self) {
        let n = match self.page {
            Page::Title => 0,
            Page::Select | Page::Arena => 1,
            _ => 2 + self.arena,
        };
        let song = self.index.music.get(n).cloned();
        if self.song != song {
            let path = song.as_ref().map(|s| format!("assets/{s}"));
            sdk::music_file(path.as_deref().map(|path| MusicFile {
                path,
                gain: 0.35,
                looped: true,
                start: 0.,
                loop_at: 0.,
            }));
            self.song = song;
        }
    }
    fn go(&mut self, page: Page) {
        self.page = page;
        self.clock = 0;
        self.paused = None;
        if page != Page::Battle {
            self.fight = None;
        }
        if page == Page::Select {
            self.locked = [false; 2];
        }
        sdk::duck(false);
        sdk::share_keyboard(self.mode == PLAYER && matches!(page, Page::Select | Page::Battle));
        sdk::release_keys();
        sdk::touch_menu(page != Page::Battle);
        self.music();
    }

    fn load(&mut self) -> Result<()> {
        self.view.stage(&self.index.arenas[self.arena])?;
        if self.picks[0] == self.picks[1] {
            // Most fighters' second model is the first in other colours.
            self.picks[1].model = cycle(self.picks[1].model, 1, self.fighter(1).models.len());
        }
        for (i, pick) in self.picks.into_iter().enumerate().take(if self.mode == GALLERY { 1 } else { 2 }) {
            self.view.load(i, &self.index.fighters[pick.id], pick.model)?;
        }
        if self.mode == GALLERY {
            self.clip = 0;
            self.go(Page::Gallery);
            return Ok(());
        }
        let view::View { common: Some(common), fighters: [Some(a), Some(b)], .. } = &mut self.view else {
            anyhow::bail!("no fighters")
        };
        let kits = [Kit::new(a, common)?, Kit::new(b, common)?];
        self.fight = Some(Fight::new(kits, self.mode == PRACTICE));
        self.go(Page::Battle);
        Ok(())
    }

    fn sound(&self, name: &str, volume: f32) {
        let path = format!("assets/sfx/{name}.flac");
        if sdk::file_size(&path).is_some() {
            sdk::sound_file(SoundFile { path: &path, volume, speed: 1., voice: None, loop_at: None });
        }
    }
    /// The disc does not say which sound is for what: these were picked by their shape.
    fn sounds(&mut self) {
        let Some(f) = &mut self.fight else { return };
        let (n, events) = (f.ticks, std::mem::take(&mut f.events));
        for e in events {
            match e {
                Event::Swing => self.sound(["07", "26"][n as usize % 2], 0.4),
                Event::Blast => self.sound("25", 0.6),
                Event::Block => self.sound("18", 0.9),
                Event::Fight => self.sound("08", 0.6),
                Event::Over => self.sound("01", 0.9),
                Event::Hit { heavy: true } => self.sound("20", 0.9),
                Event::Hit { .. } => self.sound(["02", "05", "06"][n as usize % 3], 0.9),
                Event::Slam => self.sound("23", 0.9),
            }
        }
    }

    fn battle(&mut self, input: &Input) {
        let Some(f) = &mut self.fight else { return };
        if let Some(row) = &mut self.paused {
            match input.keys.first().map(|k| k.1) {
                Some(Key::Up) => *row = cycle(*row, -1, PAUSE.len()),
                Some(Key::Down) => *row = cycle(*row, 1, PAUSE.len()),
                Some(Key::Back) => (self.paused, _) = (None, sdk::duck(false)),
                Some(Key::Start | Key::Button(_)) => match *row {
                    0 => (self.paused, _) = (None, sdk::duck(false)),
                    1 => self.go(Page::Select),
                    _ => self.go(Page::Title),
                },
                _ => {}
            }
            return;
        }
        let over = f.finished() && matches!(f.phase, fight::Phase::Over(n) if n > 150);
        match input.keys.first().map(|k| k.1) {
            Some(Key::Start) if over => return self.go(Page::Loading),
            Some(Key::Back) if over => return self.go(Page::Select),
            Some(Key::Start | Key::Back) => {
                (self.paused, _) = (Some(0), sdk::duck(true));
                sdk::release_keys();
                return;
            }
            _ if input.blurred && self.mode != WATCH => {
                (self.paused, _) = (Some(0), sdk::duck(true));
                return;
            }
            _ if over && self.mode == WATCH => return self.go(Page::Loading),
            _ => {}
        }
        let mut pads = [input.pads[0], input.pads[1]];
        match self.mode {
            0 => pads[1] = self.cpu[1].pad(f, 1),
            PRACTICE => pads[1] = 0,
            WATCH => pads = [self.cpu[0].pad(f, 0), self.cpu[1].pad(f, 1)],
            _ => {}
        }
        f.tick(pads);
        self.sounds();
    }

    fn select(&mut self, side: usize, key: Key) {
        // Alone, one player picks for both sides in turn.
        let side = if self.mode == PLAYER { side.min(1) } else { usize::from(self.locked[0]) };
        let count = self.index.fighters.len();
        let models = self.fighter(side).models.len();
        let p = &mut self.picks[side];
        match key {
            Key::Back if self.locked.contains(&true) => return self.locked = [false; 2],
            Key::Back => return self.go(Page::Title),
            _ if self.locked[side] => return,
            Key::Left => *p = Pick { id: cycle(p.id, -1, count), model: 0 },
            Key::Right => *p = Pick { id: cycle(p.id, 1, count), model: 0 },
            Key::Up => p.model = cycle(p.model, -1, models),
            Key::Down => p.model = cycle(p.model, 1, models),
            Key::Start | Key::Button(_) => self.locked[side] = true,
        }
        if self.locked == [true; 2] || self.locked[0] && self.mode == GALLERY {
            self.go(Page::Arena);
        }
    }

    fn menu(&mut self, side: usize, key: Key) {
        if self.page != Page::Gallery {
            self.sound(if matches!(key, Key::Start | Key::Button(_)) { "16" } else { "18" }, 0.4);
        }
        match (self.page, key) {
            (Page::Title, Key::Up | Key::Left) => self.mode = cycle(self.mode, -1, MODES.len()),
            (Page::Title, Key::Down | Key::Right) => self.mode = cycle(self.mode, 1, MODES.len()),
            (Page::Title, Key::Back) => sdk::exit(""),
            (Page::Title, _) => self.go(Page::Select),
            (Page::Select, _) => self.select(side, key),
            (Page::Arena, Key::Left | Key::Up) => self.arena = cycle(self.arena, -1, self.index.arenas.len()),
            (Page::Arena, Key::Right | Key::Down) => self.arena = cycle(self.arena, 1, self.index.arenas.len()),
            (Page::Arena, Key::Back) => self.go(Page::Select),
            (Page::Arena, _) => self.go(Page::Loading),
            (Page::Gallery, Key::Button(b @ (0 | 1))) => {
                let clips = self.view.fighters[0].as_ref().map_or(1, |m| m.names.len());
                self.clip = cycle(self.clip, if b == 0 { -1 } else { 1 }, clips);
                self.clock = 0;
            }
            (Page::Gallery, Key::Button(_)) => self.still = !self.still,
            (Page::Gallery, Key::Start | Key::Back) => self.go(Page::Select),
            _ => {}
        }
    }

    fn tick(&mut self, input: &Input) -> Result<()> {
        if self.page != Page::Gallery || !self.still {
            self.clock += 1;
        }
        match self.page {
            Page::Battle => self.battle(input),
            Page::Loading if self.clock > 2 => self.load()?,
            Page::Loading => {}
            _ => {
                if self.page == Page::Gallery {
                    let held = |b| f32::from(u8::from(input.pads[0] & b != 0));
                    self.yaw += (held(button::RIGHT) - held(button::LEFT)) * 0.04;
                    self.far = (self.far + (held(button::DOWN) - held(button::UP)) * 0.05).clamp(1.5, 9.);
                }
                for &(side, key) in &input.keys {
                    self.menu(usize::from(side), key);
                }
            }
        }
        Ok(())
    }

    fn draw(&mut self, size: [f32; 2]) -> Result<()> {
        let aspect = (size[0] / size[1].max(1.)).max(0.3);
        match (self.page, &self.fight) {
            (Page::Battle, Some(f)) => self.view.battle(f, aspect)?,
            (Page::Gallery, _) => {
                let secs = self.view.fighters[0].as_mut().context("no fighter")?.secs(self.clip)?;
                let time = (self.clock as f32 / 60.) % secs.max(0.02);
                self.view.show((self.clip, time), self.yaw, self.far)?;
            }
            (Page::Select | Page::Arena, _) => {
                self.pictures()?;
                sdk::scene::show(None);
            }
            _ => sdk::scene::show(None),
        }
        sdk::draw(ui::draw(self, size));
        Ok(())
    }
}

struct App(Option<Budokai3>);

impl App {
    fn run(&mut self, step: impl FnOnce(&mut Budokai3) -> Result<()>) {
        if let Some(g) = &mut self.0
            && let Err(e) = step(g)
        {
            sdk::exit(&format!("Budokai 3: {e:#}"));
            self.0 = None;
        }
    }
}
impl Game for App {
    fn new() -> Self {
        sdk::log_panics();
        let game = Budokai3::open();
        if let Err(e) = &game {
            sdk::exit(&format!("Budokai 3: {e:#}"));
        }
        Self(game.ok())
    }
    fn tick(&mut self, input: &Input) {
        self.run(|g| g.tick(input));
    }
    fn draw(&mut self, size: [f32; 2]) {
        self.run(|g| g.draw(size));
    }
}
sdk::game!(App);

#[cfg(test)]
mod tests;
