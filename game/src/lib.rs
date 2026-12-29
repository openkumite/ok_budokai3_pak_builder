//! Dragon Ball Z: Budokai 3 for OpenKumite: local fights with the player's own converted disc.
mod cpu;
mod fight;
mod model;
mod moves;
mod ui;
mod view;

use anyhow::{Context, Result, ensure};
use cpu::Cpu;
use fight::{Act, Event, FULL, Fight, Phase};
use kumite_sdk::{self as sdk, Game, Input, Key, MusicFile, SoundFile, TouchButton, TouchPlace, button};
use moves::{Book, E, G, K, Kit, P};
use serde::Deserialize;
use std::rc::Rc;

/// The menu's list of fighters: this many in a row.
pub const COLUMNS: usize = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Com,
    Versus,
    Watch,
    Practice,
    /// Two against two.
    Team,
    /// Each of four against all others.
    Free,
    Gallery,
}
/// A line of the menu: a word of the disc's, or a name in its letters.
pub struct Line {
    pub mode: Mode,
    pub picture: Option<(&'static str, [f32; 4])>,
    pub name: &'static str,
}
pub const LINES: [Line; 7] = [
    Line::new(Mode::Com, ui::duel(0), ""),
    Line::new(Mode::Versus, ui::duel(1), ""),
    Line::new(Mode::Watch, ui::duel(3), ""),
    Line::new(Mode::Team, None, "Team Battle 2 - 2"),
    Line::new(Mode::Free, None, "Free for All"),
    Line::new(Mode::Practice, ui::word(3, 144.), ""),
    Line::new(Mode::Gallery, None, "Motion Gallery"),
];
const PAUSE: [&str; 5] = ["continue", "again", "commands", "reselect", "return"];
const AFTER: [&str; 3] = ["again", "reselect", "return"];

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
    /// The file with its commands, moves and hits.
    moves: String,
    /// The folder of its voice.
    voice: String,
    models: Vec<Look>,
}
/// A costume, with all the forms it goes through; the first is itself.
#[derive(Deserialize)]
struct Look {
    file: String,
    forms: Vec<Form>,
}
#[derive(Deserialize)]
struct Form {
    file: String,
    face: String,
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
/// Shows a picture and gives its size.
fn picture(texture: u32, file: &str) -> Result<[f32; 2]> {
    let png = png(&read(file)?)?;
    ensure!(sdk::texture(texture, [png.width(), png.height()], true, &png), "{file} refused");
    Ok([png.width() as f32, png.height() as f32])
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
    Menu,
    Select,
    Arena,
    /// A form of a fighter is read on each tick.
    Loading,
    Battle,
    Gallery,
}

struct Budokai3 {
    index: Index,
    art: ui::Art,
    view: view::View,
    page: Page,
    clock: u32,
    cursor: usize,
    mode: Mode,
    picks: [Pick; 4],
    locked: [bool; 4],
    /// Who plays besides the first, in the modes for four.
    joined: [bool; 4],
    arena: usize,
    /// The busts that are shown, with their sizes, and the arena's photo.
    busts: [Option<(usize, [f32; 2])>; 4],
    photo: Option<usize>,
    faces: [Option<Pick>; 4],
    done: usize,
    shared: Book,
    fight: Option<Fight>,
    cpu: [Cpu; 4],
    paused: Option<usize>,
    pauser: u8,
    /// The list of commands is open over the pause.
    skills: bool,
    clip: usize,
    still: bool,
    yaw: f32,
    far: f32,
    song: Option<String>,
}

/// The four buttons on a touch screen, and those pressed together, which one thumb cannot.
fn touch_buttons() -> Vec<TouchButton> {
    let list = [
        (TouchPlace::Left, "P", P),
        (TouchPlace::Top, "K", K),
        (TouchPlace::Bottom, "G", G),
        (TouchPlace::Right, "E", E),
        (TouchPlace::TopLeft, "P+K", P | K),
        (TouchPlace::BottomLeft, "P+G", fight::THROW),
        (TouchPlace::TopRight, "P+K+G", fight::FORM),
        (TouchPlace::BottomRight, "P+K+G+E", fight::ALL),
    ];
    // They hold a pad's buttons, in the engine's own order of these: cross, circle, square, triangle.
    let pad = |b: u16| [(G, 1), (E, 2), (P, 4), (K, 8)].iter().filter(|k| b & k.0 != 0).map(|k| k.1).sum();
    list.map(|(place, label, buttons)| TouchButton { place, label: label.into(), buttons: pad(buttons) }).into()
}

impl Budokai3 {
    fn open() -> Result<Self> {
        let index: Index = serde_json::from_slice(&read("index.json")?)?;
        ensure!(index.format == 2 && index.fighters.len() > 1 && !index.arenas.is_empty(), "build this pak again");
        let at = |name: &str| index.fighters.iter().position(|f| f.name == name).with_context(|| format!("no {name}"));
        let picks = [at("Goku")?, at("Vegeta")?, at("Piccolo")?, at("Frieza")?].map(|id| Pick { id, model: 0 });
        let common = index.fighters[picks[0].id].models[0].file.clone();
        let mut view = view::View::open()?;
        // The common motions are in the file of the disc's first Goku.
        view.common = Some(model::Model::motions(&common)?);
        sdk::touch_pad(touch_buttons());
        sdk::touch_menu(false);
        let mut g = Self {
            art: ui::Art::load()?,
            shared: serde_json::from_slice(&read("moves/common.json")?)?,
            index,
            view,
            page: Page::Title,
            clock: 0,
            cursor: 0,
            mode: Mode::Com,
            picks,
            locked: [false; 4],
            joined: [true, false, false, false],
            arena: 1,
            busts: [None; 4],
            photo: None,
            faces: [None; 4],
            done: 0,
            fight: None,
            cpu: [7, 40503, 977, 31].map(Cpu::new),
            paused: None,
            pauser: 0,
            skills: false,
            clip: 0,
            still: false,
            yaw: 1.,
            far: 4.,
            song: None,
        };
        g.music();
        Ok(g)
    }
    fn fighter(&self, seat: usize) -> &Fighter {
        &self.index.fighters[self.picks[seat].id]
    }
    fn look(&self, seat: usize) -> &Look {
        let models = &self.fighter(seat).models;
        &models[self.picks[seat].model.min(models.len() - 1)]
    }
    fn seats(&self) -> usize {
        match self.mode {
            Mode::Gallery => 1,
            Mode::Team | Mode::Free => 4,
            _ => 2,
        }
    }
    fn human(&self, seat: usize) -> bool {
        match self.mode {
            Mode::Watch => false,
            Mode::Versus => seat < 2,
            Mode::Team | Mode::Free => self.joined[seat],
            _ => seat == 0,
        }
    }
    /// Of a seat: its own colour, or its team's.
    fn colour(&self, seat: usize) -> usize {
        if self.mode == Mode::Team { seat % 2 } else { seat }
    }
    /// The seat the first player chooses for, once their own is chosen.
    fn turn(&self) -> Option<usize> {
        match self.mode {
            Mode::Versus => None,
            _ => (0..self.seats()).find(|i| !self.locked[*i] && (*i == 0 || !self.human(*i))),
        }
    }
    fn pauses(&self) -> &'static [&'static str] {
        let over = self.fight.as_ref().is_some_and(|f| matches!(f.phase, Phase::Over(_)));
        if over { &AFTER } else { &PAUSE }
    }
    fn loaded(&self) -> f32 {
        let all: usize = (0..self.seats()).map(|i| self.look(i).forms.len() + 1).sum();
        self.done as f32 / all.max(1) as f32
    }

    /// Keeps the menu's pictures on the current picks.
    fn pictures(&mut self) -> Result<()> {
        for i in 0..self.seats() {
            let id = self.picks[i].id;
            if self.busts[i].is_none_or(|b| b.0 != id) {
                self.busts[i] = Some((id, picture(ui::BUST + i as u32, &format!("pictures/bust_{id}.png"))?));
            }
        }
        if self.page == Page::Arena && self.photo != Some(self.arena) {
            let own = match self.index.arenas.get(self.arena) {
                Some(a) => (format!("pictures/stage_{}.png", self.arena), a.thumb.clone()),
                None => ("pictures/stage_random.png".into(), String::new()),
            };
            let file = if sdk::file_size(&format!("assets/{}", own.0)).is_some() { own.0 } else { own.1 };
            picture(ui::PHOTO, &file)?;
            self.photo = Some(self.arena);
        }
        Ok(())
    }
    fn music(&mut self) {
        let n = match self.page {
            Page::Title => 0,
            Page::Menu | Page::Select | Page::Arena => 1,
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
        (self.paused, self.skills) = (None, false);
        match page {
            Page::Battle => {}
            Page::Loading => (self.fight, self.done) = (None, 0),
            _ => self.fight = None,
        }
        if page == Page::Select {
            self.locked = [false; 4];
        }
        sdk::duck(false);
        sdk::share_keyboard(self.mode == Mode::Versus && matches!(page, Page::Select | Page::Battle));
        sdk::release_keys();
        self.music();
    }

    /// One step of the loading: a form, or a fighter's moves.
    fn load(&mut self) -> Result<()> {
        if self.done == 0 {
            if self.arena >= self.index.arenas.len() {
                self.arena = sdk::random() as usize % self.index.arenas.len();
                self.music();
            }
            self.view.stage(&self.index.arenas[self.arena])?;
            for i in 1..self.seats() {
                // The same twice wears another costume, where there is one.
                while (0..i).any(|j| self.picks[j] == self.picks[i]) {
                    let count = self.fighter(i).models.len();
                    self.picks[i].model = cycle(self.picks[i].model, 1, count);
                    if i >= count {
                        break;
                    }
                }
            }
            self.view.actors.truncate(self.seats());
        }
        self.done += 1;
        for i in 0..self.seats() {
            let pick = self.picks[i];
            let f = &self.index.fighters[pick.id];
            let look = &f.models[pick.model.min(f.models.len() - 1)];
            if self.view.load(i, &f.name, look)? {
                return Ok(());
            }
            let actor = &mut self.view.actors[i];
            if actor.kit.is_none() {
                let book = serde_json::from_slice(&read(&f.moves)?).with_context(|| f.moves.clone())?;
                let common = self.view.common.as_mut().context("no common motions")?;
                actor.kit = Some(Rc::new(Kit::new(&mut actor.forms[0], common, book, &self.shared, look.forms.len())?));
                return Ok(());
            }
            if self.faces[i] != Some(pick) {
                for (k, form) in look.forms.iter().enumerate().take(ui::FORMS as usize) {
                    picture(ui::FACE + i as u32 * ui::FORMS + k as u32, &form.face)?;
                }
                self.faces[i] = Some(pick);
            }
        }
        if self.mode == Mode::Gallery {
            self.clip = 0;
            self.go(Page::Gallery);
            return Ok(());
        }
        let kits: Vec<Rc<Kit>> = self.view.actors.iter().filter_map(|a| a.kit.clone()).collect();
        let teams: Vec<u8> = (0..4).map(|i| self.colour(i) as u8).collect();
        self.fight = Some(Fight::new(kits, &teams, self.mode == Mode::Practice));
        self.go(Page::Battle);
        Ok(())
    }

    fn sound(&self, name: &str, volume: f32) {
        let path = format!("assets/{name}.flac");
        if sdk::file_size(&path).is_some() {
            sdk::sound_file(SoundFile { path: &path, volume, speed: 1., voice: None, loop_at: None });
        }
    }
    /// The moves' own sounds and voices are the disc's. Which sound a blow makes it does not say: these were picked by
    /// their shape, and the cries by their length.
    fn sounds(&mut self) {
        let Some(f) = &mut self.fight else { return };
        let (n, events) = (f.ticks as usize, std::mem::take(&mut f.events));
        let voice = |i: usize, k: usize| format!("{}/{k:02}", self.index.fighters[self.picks[i].id].voice);
        for e in events {
            let (name, volume) = match e {
                Event::Cue(_, false, k) => (format!("battle/{k:02}"), 0.9),
                Event::Cue(i, true, k) => (voice(i, k.into()), 0.8),
                Event::Cry(i, strong) => (voice(i, usize::from(strong) * 6 + n % 6), 0.8),
                Event::Vanish => ("sfx/21".into(), 0.8),
                Event::Block => ("sfx/18".into(), 0.9),
                Event::Break => ("sfx/19".into(), 0.9),
                Event::Fight => ("sfx/08".into(), 0.6),
                Event::Over => ("sfx/01".into(), 0.9),
                Event::Hit { heavy: true } => ("sfx/20".into(), 0.9),
                Event::Hit { .. } => (format!("sfx/{:02}", [2, 5, 6][n % 3]), 0.9),
                Event::Slam => ("sfx/23".into(), 0.9),
            };
            self.sound(&name, volume);
        }
    }

    fn choose(&mut self, line: &str) {
        match line {
            "continue" => (self.paused, _) = (None, sdk::duck(false)),
            "again" => self.go(Page::Loading),
            "commands" => self.skills = true,
            "reselect" => self.go(Page::Select),
            _ => self.go(Page::Menu),
        }
    }
    fn battle(&mut self, input: &Input) {
        let lines = self.pauses();
        if let Some(row) = self.paused {
            let Some(&(_, key)) = input.keys.first() else { return };
            let over = lines.len() == AFTER.len();
            match key {
                _ if self.skills => self.skills = false,
                Key::Up => self.paused = Some(cycle(row, -1, lines.len())),
                Key::Down => self.paused = Some(cycle(row, 1, lines.len())),
                Key::Back | Key::Button(3) if !over => self.choose("continue"),
                Key::Start | Key::Button(_) => self.choose(lines[row.min(lines.len() - 1)]),
                _ => {}
            }
            sdk::release_keys();
            return;
        }
        let humans: [bool; 4] = [0, 1, 2, 3].map(|i| self.human(i));
        let watch = self.mode == Mode::Watch;
        let practice = self.mode == Mode::Practice;
        let Some(f) = &mut self.fight else { return };
        let stop = input.keys.iter().find(|k| matches!(k.1, Key::Start | Key::Back));
        if let Phase::Over(n) = f.phase {
            if n > 330 && watch {
                return self.go(Page::Loading);
            }
            if n > 330 || n > 130 && !input.keys.is_empty() {
                self.paused = Some(0);
                sdk::release_keys();
                return;
            }
        } else if stop.is_some() || input.blurred && !watch {
            (self.paused, self.pauser) = (Some(0), stop.map_or(0, |k| k.0));
            sdk::duck(true);
            sdk::release_keys();
            return;
        }
        let pads: Vec<u16> = (0..f.players.len())
            .map(|i| match () {
                _ if humans[i] => input.pads[i],
                _ if practice => 0,
                _ => self.cpu[i].pad(f, i),
            })
            .collect();
        // Practice is for every move: ki comes back as soon as one is over.
        if practice && f.players[0].act == Act::Free {
            f.players[0].ki = FULL;
        }
        f.tick(&pads);
        self.sounds();
    }

    fn select(&mut self, side: usize, key: Key) {
        let four = self.seats() == 4;
        if four && side > 0 && !self.joined[side] {
            // Another pad takes one of the computer's seats.
            if matches!(key, Key::Start | Key::Button(_)) {
                (self.joined[side], self.locked[side]) = (true, false);
            }
            return;
        }
        // Who is alone chooses for the computer too.
        let seat = if side == 0 { self.turn().unwrap_or(0) } else { side };
        let seat = if self.mode == Mode::Versus { side.min(1) } else { seat };
        if side > 0 && !self.human(side) {
            return;
        }
        let count = self.index.fighters.len();
        let models = self.fighter(seat).models.len();
        let random = sdk::random() as usize;
        let p = &mut self.picks[seat];
        let (row, column) = (p.id / COLUMNS, p.id % COLUMNS);
        let rows = count.div_ceil(COLUMNS);
        // The last row is shorter.
        let place = |row: usize, column: usize| (row * COLUMNS + column).min(count - 1);
        match key {
            Key::Back | Key::Button(3) => {
                if self.locked.contains(&true) {
                    self.locked = [false; 4];
                } else {
                    self.go(Page::Menu);
                }
                return;
            }
            _ if self.locked[seat] => return,
            Key::Left => *p = Pick { id: cycle(p.id, -1, count), model: 0 },
            Key::Right => *p = Pick { id: cycle(p.id, 1, count), model: 0 },
            Key::Up => *p = Pick { id: place(cycle(row, -1, rows), column), model: 0 },
            Key::Down => *p = Pick { id: place(cycle(row, 1, rows), column), model: 0 },
            Key::Button(1) => p.model = cycle(p.model, 1, models),
            Key::Button(2) => *p = Pick { id: random % count, model: 0 },
            Key::Start | Key::Button(_) => self.locked[seat] = true,
        }
        if (0..self.seats()).all(|i| self.locked[i]) {
            self.go(if self.mode == Mode::Gallery { Page::Loading } else { Page::Arena });
        }
    }

    fn menu(&mut self, side: usize, key: Key) {
        let yes = matches!(key, Key::Start | Key::Button(0..=2));
        if self.page != Page::Gallery {
            self.sound(if yes { "sfx/16" } else { "sfx/18" }, 0.4);
        }
        match (self.page, key) {
            (Page::Title, Key::Back) => sdk::exit(""),
            (Page::Title, _) => self.go(Page::Menu),
            (Page::Menu, Key::Up | Key::Left) => self.cursor = cycle(self.cursor, -1, LINES.len()),
            (Page::Menu, Key::Down | Key::Right) => self.cursor = cycle(self.cursor, 1, LINES.len()),
            (Page::Menu, Key::Back | Key::Button(3)) => self.go(Page::Title),
            (Page::Menu, _) => {
                self.mode = LINES[self.cursor].mode;
                self.joined = [true, false, false, false];
                self.go(Page::Select);
            }
            (Page::Select, _) => self.select(side, key),
            // One more than there are: any of them.
            (Page::Arena, Key::Left | Key::Up) => self.arena = cycle(self.arena, -1, self.index.arenas.len() + 1),
            (Page::Arena, Key::Right | Key::Down) => self.arena = cycle(self.arena, 1, self.index.arenas.len() + 1),
            (Page::Arena, Key::Back | Key::Button(3)) => self.go(Page::Select),
            (Page::Arena, _) => self.go(Page::Loading),
            (Page::Gallery, Key::Button(b @ (0 | 1))) => {
                self.clip = cycle(self.clip, if b == 1 { -1 } else { 1 }, self.view.names().len());
                self.clock = 0;
            }
            (Page::Gallery, Key::Button(2)) => self.still = !self.still,
            (Page::Gallery, Key::Start | Key::Back | Key::Button(_)) => self.go(Page::Select),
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
                    self.menu(usize::from(side).min(3), key);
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
                let model = self.view.actors.first_mut().and_then(|a| a.forms.first_mut());
                let secs = model.context("no fighter")?.secs(self.clip)?;
                let time = (self.clock as f32 / 60.) % secs.max(0.02);
                self.view.show((self.clip, time), self.yaw, self.far)?;
            }
            (page, _) => {
                if matches!(page, Page::Select | Page::Arena | Page::Loading) {
                    self.pictures()?;
                }
                sdk::scene::show(None);
            }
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
