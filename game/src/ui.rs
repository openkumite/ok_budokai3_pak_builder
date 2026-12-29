//! The menus and the fight's display, put together from the disc's pictures. The disc's screen is 640 x 448; here it is
//! as high and as wide as the window is.
use crate::{
    Budokai3, COLUMNS, LINES, Line, Mode, Page,
    fight::{BAR, Call, Fight, HP, KI, Phase, Player},
};
use anyhow::{Context, Result, ensure};
use kumite_sdk::{self as sdk, Align, Draw};
use std::collections::HashMap;

type Color = [u8; 4];
type Rect = [f32; 4];
const WHITE: Color = [255; 4];
const GOLD: Color = [255, 214, 90, 255];
const GREY: Color = [200, 210, 225, 255];
const HIGH: f32 = 448.;
/// Of the four seats.
pub const SEATS: [Color; 4] = [[60, 150, 255, 255], [255, 80, 60, 255], [80, 220, 100, 255], [255, 200, 60, 255]];

const NAMES: &str = "clock clock_digits panel panel_broken scouter scouter_broken ki_off ki_on life_back life stock_off \
    stock_on max first hits counter crash digits damage body draw fight ko lose perfect ready time victory winner double \
    pause1 pause2 continue again reselect return commands plate buttons title_sky title_mist title_logo title_three \
    title_goku title_vegito title_broly title_buu title_frieza title_gogeta title_cell press menu_lines menu_title \
    menu_sky menu_cloud menu_rock menu_frame menu_mist duel_title duel_lines duel_sky duel_kai letters numbers \
    select_title select_blue select_red select_1p select_arrows versus versus_sun stage_title stage_ball stage_sand \
    stage_sky roster";
/// Texture numbers: the pictures by name, then the seats' busts, the arena's photo, and the seats' faces by form.
const FIRST: u32 = 20;
pub const BUST: u32 = 1;
pub const PHOTO: u32 = 5;
pub const FACE: u32 = 200;
pub const FORMS: u32 = 8;

/// A letter: its picture, where it is there, and how wide.
type Glyph = (&'static str, Rect);
pub struct Art {
    pictures: HashMap<&'static str, (u32, [f32; 2])>,
    letters: HashMap<char, Glyph>,
}
impl Art {
    pub fn load() -> Result<Self> {
        let (mut pictures, mut letters) = (HashMap::new(), HashMap::new());
        for (i, name) in NAMES.split_whitespace().enumerate() {
            let png = crate::png(&crate::read(&format!("pictures/{name}.png"))?)?;
            let id = FIRST + i as u32;
            ensure!(sdk::texture(id, [png.width(), png.height()], true, &png), "{name} refused");
            pictures.insert(name, (id, [png.width() as f32, png.height() as f32]));
            let filled = |x: u32, y: std::ops::Range<u32>| y.into_iter().any(|y| png.get_pixel(x, y).0[3] > 70);
            match name {
                "letters" => {
                    let all = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz!#$%&@-+*()?";
                    for (n, c) in all.chars().enumerate() {
                        let (x, y) = (n as u32 % 10 * 40, n as u32 / 10 * 40);
                        let used: Vec<u32> = (x..x + 40).filter(|x| filled(*x, y..y + 40)).collect();
                        let (a, b) = used.first().zip(used.last()).context("an empty letter")?;
                        letters.insert(c, (name, [*a as f32, y as f32, (b - a + 1) as f32, 40.]));
                    }
                }
                "numbers" => {
                    let mut all = "+0123456789,".chars();
                    let mut from = None;
                    for x in 0..=png.width() {
                        let on = x < png.width() && filled(x, 0..png.height());
                        match (from, on) {
                            (None, true) => from = Some(x),
                            (Some(a), false) => {
                                let at = [a as f32, 0., (x - a) as f32, png.height() as f32];
                                all.next().filter(|c| *c != '+').map(|c| letters.insert(c, (name, at)));
                                from = None;
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(Self { pictures, letters })
    }
}

struct Screen<'a> {
    out: Vec<Draw>,
    art: &'a Art,
    scale: f32,
    /// The window's width in the disc's points.
    wide: f32,
    time: f32,
}
impl Screen<'_> {
    fn rect(&self, r: Rect) -> Rect {
        r.map(|x| x * self.scale)
    }
    fn fill(&mut self, r: Rect, color: Color) {
        self.out.push(Draw::Rect { at: self.rect(r), round: 0., color });
    }
    fn part(&self, name: &str, [x, y, w, h]: Rect) -> Option<(u32, Rect)> {
        let &(id, [a, b]) = self.art.pictures.get(name)?;
        Some((id, [x / a, y / b, w / a, h / b]))
    }
    fn size(&self, name: &str) -> [f32; 2] {
        self.art.pictures.get(name).map_or([1.; 2], |p| p.1)
    }
    /// The part `from` of a picture, in points, at `at`.
    fn draw(&mut self, name: &str, from: Rect, at: Rect, tint: Color) {
        if let Some((texture, from)) = self.part(name, from) {
            self.out.push(Draw::Image { texture, at: self.rect(at), from, tint });
        }
    }
    /// The same, left and right changed where `flip`.
    fn turned(&mut self, texture: u32, from: Rect, at: Rect, [r, g, b, a]: Color, flip: bool) {
        let [x, y, w, h] = self.rect(at);
        let (l, r_) = if flip { (x + w, x) } else { (x, x + w) };
        let soft = |c: u8| (u32::from(c) * u32::from(a) / 255) as u8;
        let tint = [soft(r), soft(g), soft(b), a];
        self.out.push(Draw::Quad { texture, corners: [[l, y], [r_, y], [r_, y + h], [l, y + h]], from, tint });
    }
    fn whole(&mut self, name: &str, at: Rect, tint: Color) {
        let [w, h] = self.size(name);
        self.draw(name, [0., 0., w, h], at, tint);
    }
    /// A whole picture in its own size times `size`, its middle at `x`, `y`.
    fn mid(&mut self, name: &str, x: f32, y: f32, size: f32, tint: Color) {
        let [w, h] = self.size(name).map(|s| s * size);
        self.whole(name, [x - w / 2., y - h / 2., w, h], tint);
    }
    /// Over the whole window, cut to its shape.
    fn back(&mut self, name: &str, tint: Color) {
        let [w, h] = self.size(name);
        let tall = (w * HIGH / self.wide).min(h);
        let across = (tall * self.wide / HIGH).min(w);
        self.draw(name, [(w - across) / 2., (h - tall) / 2., across, tall], [0., 0., self.wide, HIGH], tint);
    }
    fn width(&self, text: &str, size: f32) -> f32 {
        text.chars().map(|c| self.glyph(c).map_or(9., |g| g.1[2] - 1.)).sum::<f32>() * size
    }
    fn glyph(&self, c: char) -> Option<Glyph> {
        self.art.letters.get(&if c == '.' || c == '\'' { ',' } else { c }).copied()
    }
    /// Words in the letters of the disc's menus, around the height `y`.
    fn text(&mut self, x: f32, y: f32, size: f32, text: &str, color: Color, align: Align) {
        let wide = self.width(text, size);
        let mut x = match align {
            Align::Left => x,
            Align::Center => x - wide / 2.,
            Align::Right => x - wide,
        };
        for c in text.chars() {
            let Some((name, from)) = self.glyph(c) else {
                x += 9. * size;
                continue;
            };
            let up = if c == '\'' { 14. } else { 0. };
            let at = [x, y - (from[3] / 2. + up) * size, from[2] * size, from[3] * size];
            self.draw(name, from, at, color);
            x += (from[2] - 1.) * size;
        }
    }
    /// A number in a picture of ten digits, five in a row, around `x`.
    fn number(&mut self, name: &str, cell: [f32; 2], n: u32, [x, y]: [f32; 2], size: f32, step: f32) {
        let text = n.to_string();
        let mut x = x - (text.len() as f32 * step + cell[0] - step) * size / 2.;
        for d in text.bytes().map(|b| f32::from(b - b'0')) {
            let from = [d % 5. * cell[0], (d / 5.).floor() * cell[1], cell[0], cell[1]];
            self.draw(name, from, [x, y - cell[1] * size / 2., cell[0] * size, cell[1] * size], WHITE);
            x += step * size;
        }
    }
    /// The buttons' names as the disc has them.
    fn keys(&mut self, x: f32, y: f32, list: &[(Rect, &str)]) {
        let wide: f32 = list.iter().map(|(from, text)| from[2] * 0.8 + 6. + self.width(text, 0.55) + 18.).sum();
        let mut x = x - wide / 2.;
        for (from, text) in list {
            self.draw("buttons", *from, [x, y - 9.6, from[2] * 0.8, 19.2], WHITE);
            x += from[2] * 0.8 + 6.;
            self.text(x, y, 0.55, text, WHITE, Align::Left);
            x += self.width(text, 0.55) + 18.;
        }
    }
    fn footer(&mut self, list: &[(Rect, &str)]) {
        self.fill([0., 420., self.wide, 28.], [6, 14, 40, 190]);
        self.keys(self.wide / 2., 434., list);
    }
}
/// The signs of P, K, G and E in the picture of buttons.
const KEYS: [Rect; 4] = [[0., 48., 24., 24.], [0., 72., 24., 24.], [0., 96., 24., 24.], [0., 120., 24., 24.]];

pub fn draw(g: &Budokai3, [w, h]: [f32; 2]) -> Vec<Draw> {
    let scale = (h / HIGH).max(0.01);
    let mut s = Screen { out: vec![], art: &g.art, scale, wide: w / scale, time: g.clock as f32 };
    match g.page {
        Page::Title => title(&mut s),
        Page::Menu => menu(&mut s, g),
        Page::Select => select(&mut s, g),
        Page::Arena => arena(&mut s, g),
        Page::Loading => loading(&mut s, g),
        Page::Battle => {
            if let Some(f) = &g.fight {
                battle(&mut s, g, f);
            }
        }
        Page::Gallery => {
            let names = g.view.names();
            let wide = s.wide;
            s.fill([0., 8., wide, 30.], [6, 14, 40, 190]);
            s.text(14., 23., 0.7, &g.fighter(0).name, GOLD, Align::Left);
            let name = names.get(g.clip).map_or("", |n| n);
            s.text(wide - 14., 23., 0.6, &format!("{name}   {} - {}", g.clip + 1, names.len()), WHITE, Align::Right);
            s.footer(&[(KEYS[0], "Next"), (KEYS[1], "Last"), (KEYS[2], "Stop"), (KEYS[3], "Back")]);
        }
    }
    s.out
}

fn title(s: &mut Screen) {
    s.back("title_sky", WHITE);
    let w = s.wide;
    let time = s.time;
    let come = |k: f32| (1. - (time / 22. - k).clamp(0., 1.)).powi(2) * 90.;
    for (k, (name, x, y, size)) in [
        ("title_broly", 0.17, 200., 0.72),
        ("title_frieza", 0.86, 130., 0.85),
        ("title_buu", 0.70, 170., 0.8),
        ("title_cell", 0.32, 190., 0.8),
        ("title_gogeta", 0.60, 220., 0.62),
        ("title_vegito", 0.43, 215., 0.95),
        ("title_goku", 0.52, 230., 0.9),
    ]
    .into_iter()
    .enumerate()
    {
        s.mid(name, w * x, y + come(k as f32 * 0.35), size, WHITE);
    }
    s.whole("title_mist", [0., 240., w, 208.], WHITE);
    s.mid("title_logo", w / 2., 312., 1.05, WHITE);
    s.mid("title_three", w / 2., 372., 0.72, WHITE);
    if s.time % 50. < 34. {
        s.mid("press", w / 2., 428., 0.8, WHITE);
    }
}

fn sky(s: &mut Screen) {
    s.back("menu_sky", WHITE);
    let w = s.wide;
    for k in 0..4 {
        let k = k as f32;
        let x = (s.time * (0.12 + 0.05 * k) + 260. * k) % (w + 300.) - 160.;
        s.mid("menu_cloud", x, 70. + 46. * k, 0.8 - 0.1 * k, [255, 255, 255, 210]);
    }
    s.mid("menu_rock", w * 0.9, 330., 1., WHITE);
    s.whole("menu_mist", [0., 384., w, 64.], WHITE);
}

fn menu(s: &mut Screen, g: &Budokai3) {
    sky(s);
    let w = s.wide;
    s.mid("menu_title", 104., 62., 1., WHITE);
    let (x, top, step) = (w * 0.49, 98., 40.);
    s.fill([x - 146., top - 20., 292., step * LINES.len() as f32 + 12.], [14, 40, 90, 120]);
    s.whole("menu_frame", [x - 172., top - 44., 344., step * LINES.len() as f32 + 60.], WHITE);
    for (i, line) in LINES.iter().enumerate() {
        let on = i == g.cursor;
        let y = top + 6. + step * i as f32;
        if on {
            let beat = 150. + 60. * (s.time * 0.12).sin();
            s.fill([x - 140., y - 17., 280., 34.], [255, 170, 30, beat as u8]);
        }
        let tint = if on { WHITE } else { [205, 215, 225, 255] };
        let size = if on { 1.04 } else { 0.96 };
        match line.picture {
            Some((name, from)) => {
                let [a, b] = [from[2] * size, from[3] * size];
                s.draw(name, from, [x - a / 2., y - b / 2., a, b], tint);
            }
            None => s.text(x, y, 0.8 * size, line.name, tint, Align::Center),
        }
    }
    s.footer(&[(KEYS[0], "Choose"), (KEYS[3], "Back")]);
}

/// The disc's words of the menus.
pub const fn word(line: usize, wide: f32) -> Option<(&'static str, Rect)> {
    Some(("menu_lines", [0., 40. * line as f32, wide, 40.]))
}
pub const fn duel(line: usize) -> Option<(&'static str, Rect)> {
    Some(("duel_lines", [0., 40. * line as f32, 232., 40.]))
}

fn select(s: &mut Screen, g: &Budokai3) {
    s.back("duel_sky", [150, 170, 210, 255]);
    let w = s.wide;
    let seats = g.seats();
    let own = |i: usize| match (g.human(i), seats) {
        (true, _) => format!("{}P", i + 1),
        _ => "COM".into(),
    };
    // The busts: one on each side, or all four in the corners.
    for (i, bust) in g.busts.iter().enumerate().take(seats) {
        let left = i % 2 == 0;
        let four = seats > 2;
        let size = if four { 0.44 } else { 0.72 };
        let x = if left { 416. * size * 0.42 } else { w - 416. * size * 0.42 };
        let y = if four { 150. + 172. * (i / 2) as f32 } else { 250. };
        let [a, b] = bust.map(|b| b.1).unwrap_or([1.; 2]);
        let high = 408. * size * if a < b || a < 200. { 0.8 } else { 1. };
        let wide = high * a / b;
        let tint = if g.locked[i] || !g.human(i) && seats > 2 { WHITE } else { [225, 230, 240, 255] };
        if bust.is_some() {
            s.turned(BUST + i as u32, [0., 0., 1., 1.], [x - wide / 2., y - high / 2., wide, high], tint, !left);
        }
        let bar = if four { y + 76. } else { 392. };
        let [r, gg, b, _] = SEATS[g.colour(i)];
        let (bx, long) = if left { (0., w * 0.27) } else { (w * 0.73, w * 0.27) };
        s.fill([bx, bar - 13., long, 26.], [r / 2, gg / 2, b / 2, 215]);
        let (tx, align) = if left { (8., Align::Left) } else { (w - 8., Align::Right) };
        let name = &g.fighter(i).name;
        let fit = (long - 58.) / s.width(name, 1.);
        s.text(tx, bar, 0.55, &own(i), GOLD, align);
        let tx = if left { tx + 42. } else { tx - 42. };
        s.text(tx, bar, fit.min(0.62), name, WHITE, align);
        if g.locked[i] {
            s.text(tx, bar - 22., 0.5, "OK!", GOLD, align);
        }
    }
    s.mid("select_title", w / 2., 44., 0.85, WHITE);
    let count = g.index.fighters.len();
    let cell = (w * 0.44 / COLUMNS as f32).min(50.);
    let left = w / 2. - cell * COLUMNS as f32 / 2.;
    let top = 92.;
    s.fill([left - 5., top - 5., cell * COLUMNS as f32 + 10., cell * 7. + 10.], [8, 20, 60, 190]);
    for id in 0..count {
        let at = [left + cell * (id % COLUMNS) as f32, top + cell * (id / COLUMNS) as f32, cell, cell];
        let from = [(id % 10) as f32 * 80., (id / 10) as f32 * 80., 80., 80.];
        let chosen = (0..seats).any(|i| g.picks[i].id == id && (g.human(i) || g.locked[i]));
        s.draw("roster", from, [at[0] + 1., at[1] + 1., cell - 2., cell - 2.], if chosen { WHITE } else { GREY });
    }
    for i in (0..seats).filter(|i| g.human(*i) || g.turn() == Some(*i)) {
        let id = g.picks[i].id;
        let grow = 1.5 * i as f32;
        let at = [
            left + cell * (id % COLUMNS) as f32 - grow,
            top + cell * (id / COLUMNS) as f32 - grow,
            cell + 2. * grow,
            cell + 2. * grow,
        ];
        let at = s.rect(at);
        s.out.push(Draw::Frame { at, round: 0., width: 3. * s.scale, color: SEATS[g.colour(i)] });
    }
    s.footer(&[(KEYS[0], "Choose"), (KEYS[1], "Costume"), (KEYS[2], "Random"), (KEYS[3], "Back")]);
}

fn arena(s: &mut Screen, g: &Budokai3) {
    s.back("stage_sky", WHITE);
    let w = s.wide;
    s.whole("stage_sand", [0., 376., w, 72.], WHITE);
    if g.photo.is_some() {
        s.fill([w / 2. - 194., 86., 388., 292.], [20, 40, 110, 255]);
        let at = s.rect([w / 2. - 190., 90., 380., 284.]);
        s.out.push(Draw::Image { texture: PHOTO, at, from: [0., 0., 1., 1.], tint: WHITE });
    }
    s.mid("stage_title", 130., 52., 1., WHITE);
    let shift = 6. * (s.time * 0.12).sin();
    s.draw("select_arrows", [0., 0., 24., 32.], [w / 2. - 240. - shift, 208., 36., 48.], WHITE);
    s.draw("select_arrows", [24., 0., 24., 32.], [w / 2. + 204. + shift, 208., 36., 48.], WHITE);
    let name = g.index.arenas.get(g.arena).map_or("Random", |a| &a.name);
    s.fill([w / 2. - 190., 344., 380., 30.], [8, 20, 60, 200]);
    s.text(w / 2., 359., 0.75, name, WHITE, Align::Center);
    s.footer(&[(KEYS[0], "Fight"), (KEYS[3], "Back")]);
}

fn loading(s: &mut Screen, g: &Budokai3) {
    let w = s.wide;
    s.fill([0., 0., w, HIGH], [20, 40, 120, 255]);
    s.back("versus_sun", [120, 160, 255, 255]);
    let seats = g.seats();
    for (i, bust) in g.busts.iter().enumerate().take(seats) {
        let left = i % 2 == 0;
        let size = if seats > 2 { 0.5 } else { 0.85 };
        let y = if seats > 2 { 130. + 190. * (i / 2) as f32 } else { 236. };
        let x = if left { w * 0.23 } else { w * 0.77 };
        let [a, b] = bust.map(|b| b.1).unwrap_or([1.; 2]);
        let high = 408. * size * if a < b || a < 200. { 0.8 } else { 1. };
        s.turned(
            BUST + i as u32,
            [0., 0., 1., 1.],
            [x - high * a / b / 2., y - high / 2., high * a / b, high],
            WHITE,
            !left,
        );
    }
    if g.mode != Mode::Gallery {
        s.mid("versus", w / 2., 224., 1.3, WHITE);
    }
    s.text(w / 2., 420., 0.7, "Now Loading", WHITE, Align::Center);
    let long = 220.;
    s.fill([w / 2. - long / 2., 434., long, 5.], [0, 0, 0, 160]);
    s.fill([w / 2. - long / 2., 434., long * g.loaded(), 5.], GOLD);
}

/// A fighter's bars as the disc draws them: `x`, `y` is the outer top corner, and those on the right are mirrored.
fn bars(s: &mut Screen, seat: usize, p: &Player, [x, y]: [f32; 2], size: f32, right: bool) {
    let put = |s: &mut Screen, name: &str, from: Rect, [a, b, w, h]: Rect, tint: Color| {
        let Some((id, from)) = s.part(name, from) else { return };
        let left = if right { x - (a + w) * size } else { x + a * size };
        s.turned(id, from, [left, y + b * size, w * size, h * size], tint, right);
    };
    let broken = p.hp * 4 < HP;
    put(s, if broken { "panel_broken" } else { "panel" }, [0., 0., 248., 48.], [23., 23., 248., 48.], WHITE);
    let face = FACE + seat as u32 * FORMS + (p.form as u32).min(FORMS - 1);
    let left = if right { x - 263. * size } else { x + 206. * size };
    let part = [0.25, 0.32, 0.5, 0.4];
    s.turned(face, part, [left, y + 26. * size, 57. * size, 25.5 * size], [150, 170, 255, 215], right);
    if broken {
        put(s, "scouter_broken", [0., 0., 32., 48.], [8., 17., 32., 48.], WHITE);
    } else {
        put(s, "scouter", [0., 0., 48., 56.], [1., 13., 48., 56.], WHITE);
    }
    put(s, "life_back", [0., 0., 184., 16.], [37., 32., 184., 16.], WHITE);
    // One bar is 1000 of health; the squares are the bars behind it.
    let bar = |hp: i32| {
        if hp <= 0 { 0. } else { ((hp - 1) % BAR + 1) as f32 / BAR as f32 }
    };
    let behind = (p.hp - 1).max(0) / BAR;
    if behind > 0 {
        let color = if behind > 1 { [70, 235, 0, 255] } else { [255, 200, 0, 255] };
        put(s, "life", [0., 0., 168., 16.], [43., 32., 168., 16.], color);
        put(s, "life", [0., 0., 168., 16.], [43., 32., 168., 16.], [0, 0, 0, 90]);
    }
    let lost = if (p.trail - 1) / BAR > behind { 1. } else { bar(p.trail) };
    let color = [[255, 70, 20, 255], [255, 200, 0, 255], [70, 235, 0, 255]][(behind as usize).min(2)];
    for (share, color) in [(lost, [225, 20, 20, 255]), (bar(p.hp), color)] {
        // It empties to the outside.
        put(s, "life", [0., 0., 168. * share, 16.], [43., 32., 168. * share, 16.], color);
    }
    for k in 0..HP / BAR - 1 {
        let name = if k < behind { "stock_on" } else { "stock_off" };
        let [w, _] = s.size(name);
        put(s, name, [0., 0., w.min(8.), 8.], [48. + 9. * k as f32, 26., 7., 7.], WHITE);
    }
    for k in 0..7 {
        let share = (p.ki / KI - k as f32).clamp(0., 1.);
        let at = |h: f32| [48. + 11.2 * k as f32, 44. + 18. * (1. - h), 16., 18. * h];
        put(s, "ki_off", [0., 0., 16., 16.], at(1.), WHITE);
        if share > 0. {
            let color = if p.hyper { [255, 120, 60, 255] } else { WHITE };
            put(s, "ki_on", [0., 16. * (1. - share), 16., 16. * share], at(share), color);
        }
    }
    let color = match p.tired {
        t if t > 600. => [255, 70, 60, 255],
        t if t > 300. => [255, 210, 70, 255],
        _ => [170, 180, 255, 255],
    };
    put(s, "body", [0., 0., 32., 24.], [131., 45., 32., 20.], color);
    if p.ki >= crate::fight::FULL && s.time % 20. < 14. {
        let at = if right { x - 128. * size } else { x + 56. * size };
        s.whole("max", [at, y + 42. * size, 72. * size, 24. * size], WHITE);
    }
}

fn battle(s: &mut Screen, g: &Budokai3, f: &Fight) {
    let w = s.wide;
    let size = (w / 640.).clamp(0.7, 1.16);
    let (left, right) = (w / 2. - 296. * size, w / 2. + 296. * size);
    for (i, p) in f.players.iter().enumerate() {
        let flip = i % 2 == 1;
        let side = if flip { right } else { left };
        let second = i / 2 == 1;
        let (y, size) = if second { (62. * size, size * 0.8) } else { (0., size) };
        bars(s, i, p, [side, y], size, flip);
        if f.players.len() > 2 {
            let x = if flip { side - 48. * size } else { side + 48. * size };
            let tag = if g.human(i) { format!("{}P", i + 1) } else { "COM".into() };
            let align = if flip { Align::Right } else { Align::Left };
            s.text(x, y + 74. * size, 0.45, &tag, SEATS[g.colour(i)], align);
        }
    }
    s.whole("clock", [w / 2. - 28. * size, 14. * size, 56. * size, 56. * size], WHITE);
    if f.practice {
        s.draw("clock_digits", [0., 64., 40., 32.], [w / 2. - 17. * size, 28. * size, 34. * size, 27. * size], WHITE);
    } else {
        s.number("clock_digits", [32., 32.], f.time.div_ceil(60), [w / 2., 42. * size], 0.8 * size, 24.);
    }
    // The blows in a row, by the one who strikes.
    let duel = f.players.len() == 2;
    for (i, p) in f.players.iter().enumerate() {
        let by = if duel { 1 - i } else { i };
        let flip = by % 2 == 1;
        let row = if duel { 0. } else { 50. * (i / 2) as f32 };
        let x = if flip { w - 74. } else { 74. };
        if p.combo > 1 && p.since < 60 && duel {
            let grow = 1. + 0.5 * (1. - p.since as f32 / 8.).max(0.);
            s.number("digits", [24., 24.], p.combo, [x, 122. + row], 1.35 * grow, 16.);
            s.mid("hits", x, 146. + row, 1.1, WHITE);
            s.mid("damage", x - 26., 168. + row, 0.8, WHITE);
            s.number("digits", [24., 24.], p.hurt as u32, [x + 24., 168. + row], 0.8, 15.);
        }
        if let Some((call, age)) = p.call {
            let name = match call {
                Call::First => "first",
                Call::Counter => "counter",
                Call::Crash => "crash",
            };
            let x = if i % 2 == 1 { w - 90. } else { 90. };
            let slide = (1. - age as f32 / 8.).max(0.) * 120. * if i % 2 == 1 { 1. } else { -1. };
            s.mid(name, x + slide, 96. + 50. * (i / 2) as f32, 1.1, WHITE);
        }
    }
    if g.mode == Mode::Practice && g.paused.is_none() {
        s.keys(w / 2., 434., &[(KEYS[0], "Punch"), (KEYS[1], "Kick"), (KEYS[2], "Guard"), (KEYS[3], "Energy")]);
    }
    let pop = |n: u32| 1. + 0.8 * (1. - n as f32 / 9.).max(0.);
    match f.phase {
        Phase::Ready(n) if n < 60 => s.mid("ready", w / 2., 200., pop(n), WHITE),
        Phase::Ready(n) => s.mid("fight", w / 2., 200., 1.2 * pop(n - 60), WHITE),
        Phase::Over(n) => {
            let win = f.winner();
            let standing = |i: usize| f.players.get(i).is_some_and(|p| Some(p.team) == win);
            let fallen = f.players.iter().any(|p| p.hp <= 0);
            let word = match win {
                None if fallen => "double",
                None => "draw",
                Some(_) if f.time == 0 && !f.practice => "time",
                _ => "ko",
            };
            if n < 100 {
                s.mid(word, w / 2., 200., 1.2 * pop(n), WHITE);
            } else if win.is_some() {
                // One who plays alone wins or loses, two see who won.
                let alone = (0..f.players.len()).filter(|i| g.human(*i)).count() == 1;
                let unhurt = f.players.iter().all(|p| Some(p.team) != win || p.hp == HP);
                let word = match () {
                    _ if alone && !standing(0) => "lose",
                    _ if unhurt => "perfect",
                    _ if alone => "victory",
                    _ => "winner",
                };
                s.mid(word, w / 2., 190., pop(n - 100), WHITE);
                if let Some(i) = f.players.iter().position(|p| Some(p.team) == win) {
                    s.text(w / 2., 250., 0.9, &g.fighter(i).name, WHITE, Align::Center);
                }
            }
        }
        _ => {}
    }
    if let Some(row) = g.paused {
        paused(s, g, row, f);
    }
}

fn paused(s: &mut Screen, g: &Budokai3, row: usize, f: &Fight) {
    let w = s.wide;
    s.fill([0., 0., w, HIGH], [0, 8, 30, 150]);
    let over = matches!(f.phase, Phase::Over(_));
    if !over {
        s.mid(if g.pauser % 2 == 1 { "pause2" } else { "pause1" }, w / 2., 96., 1.3, WHITE);
    }
    if g.skills {
        // Between the two halves of a touch pad.
        s.fill([w / 2. - 184., 126., 372., 280.], [10, 40, 80, 225]);
        // As the disc names the buttons: the picture's place, and what they do.
        let list: [(Rect, &str); 11] = [
            ([72., 0., 48., 24.], ""),
            ([0., 48., 24., 24.], "Punch series"),
            ([0., 72., 24., 24.], "Kick series"),
            ([128., 0., 48., 24.], "Strong blow"),
            ([128., 24., 48., 24.], "Throw"),
            ([128., 48., 48., 24.], "Heavy kick"),
            ([0., 120., 24., 24.], "Ki blasts, or fly after a foe"),
            ([176., 24., 40., 24.], "Death move"),
            ([128., 72., 72., 24.], "Transform with high ki"),
            ([128., 96., 88., 24.], "Hyper mode, then Dragon Rush"),
            ([168., 120., 40., 24.], "Dodge"),
        ];
        for (i, (from, text)) in list.iter().skip(1).enumerate() {
            let y = 146. + 23. * i as f32;
            s.draw("buttons", *from, [w / 2. - 176., y - 11., from[2], 24.], WHITE);
            s.text(w / 2. - 80., y, 0.5, text, WHITE, Align::Left);
        }
        s.text(w / 2., 384., 0.5, "Hold guard and press back twice to charge ki", GOLD, Align::Center);
        return;
    }
    for (i, name) in g.pauses().iter().enumerate() {
        let y = 156. + 42. * i as f32;
        let on = i == row;
        s.whole(
            "plate",
            [w / 2. - 120., y - 17., 240., 34.],
            if on { [255, 190, 60, 255] } else { [255, 255, 255, 220] },
        );
        s.mid(name, w / 2., y, if on { 1.1 } else { 1. }, if on { WHITE } else { [200, 210, 220, 255] });
    }
    s.footer(&[(KEYS[0], "Choose"), (KEYS[3], "Back")]);
}

/// The lines of the menu are the disc's own words where it has them.
impl Line {
    pub const fn new(mode: Mode, picture: Option<(&'static str, Rect)>, name: &'static str) -> Self {
        Self { mode, picture, name }
    }
}
