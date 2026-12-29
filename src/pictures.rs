//! The disc's pictures the game draws its menus and bars with.
use anyhow::{Context, Result};
use ok_budokai3_converter::{
    disc::Afs,
    formats::{Image, amb, amt, is},
    glb,
};
use ok_converter_common::io::Vfs;

/// Name, entry, the block in it (the entry itself without), and the picture.
type Piece = (&'static str, usize, Option<usize>, usize);
const BARS: Option<usize> = Some(3);
const CALLS: Option<usize> = Some(5);
const PAUSE: Option<usize> = Some(8);
#[rustfmt::skip]
const ENGLISH: &[Piece] = &[
    ("clock", 0, Some(1), 0), ("clock_digits", 0, Some(1), 2),
    ("panel", 0, BARS, 0), ("panel_broken", 0, BARS, 1), ("scouter", 0, BARS, 3), ("scouter_broken", 0, BARS, 4),
    ("ki_off", 0, BARS, 7), ("ki_on", 0, BARS, 9), ("life_back", 0, BARS, 10), ("life", 0, BARS, 11),
    ("stock_off", 0, BARS, 12), ("stock_on", 0, BARS, 13), ("max", 0, BARS, 15), ("first", 0, BARS, 16),
    ("hits", 0, BARS, 17), ("counter", 0, BARS, 18), ("crash", 0, BARS, 19), ("digits", 0, BARS, 20),
    ("damage", 0, BARS, 21), ("body", 0, BARS, 22),
    ("draw", 0, CALLS, 1), ("fight", 0, CALLS, 2), ("ko", 0, CALLS, 4), ("lose", 0, CALLS, 5),
    ("perfect", 0, CALLS, 7), ("ready", 0, CALLS, 8), ("time", 0, CALLS, 11), ("victory", 0, CALLS, 12),
    ("winner", 0, CALLS, 13), ("double", 0, CALLS, 14),
    ("pause1", 0, PAUSE, 1), ("pause2", 0, PAUSE, 2), ("continue", 0, PAUSE, 6), ("again", 0, PAUSE, 7),
    ("reselect", 0, PAUSE, 10), ("return", 0, PAUSE, 11), ("commands", 0, PAUSE, 42), ("plate", 0, PAUSE, 57),
    ("buttons", 0, PAUSE, 64),
    ("title_sky", 2099, None, 13), ("title_mist", 2099, None, 22), ("title_logo", 2099, None, 8),
    ("title_three", 2099, None, 23), ("title_goku", 2099, None, 9), ("title_vegito", 2099, None, 0),
    ("title_broly", 2099, None, 1), ("title_buu", 2099, None, 2), ("title_frieza", 2099, None, 3),
    ("title_gogeta", 2099, None, 7), ("title_cell", 2099, None, 24), ("press", 2028, None, 5),
    ("menu_lines", 2087, None, 0), ("menu_title", 2087, None, 1), ("menu_sky", 2087, None, 19),
    ("menu_cloud", 2087, None, 4), ("menu_rock", 2087, None, 7), ("menu_frame", 2087, None, 5),
    ("menu_mist", 2087, None, 14), ("duel_title", 2109, None, 8), ("duel_lines", 2109, None, 14),
    ("duel_sky", 2109, None, 10), ("duel_kai", 2109, None, 2), ("duel_bubble", 2109, None, 6),
    ("letters", 2085, None, 5), ("numbers", 2011, None, 7), ("select_title", 2103, None, 14),
    ("select_blue", 2083, None, 8), ("select_red", 2083, None, 11), ("select_1p", 2081, None, 15),
    ("select_arrows", 2083, None, 0), ("versus", 2101, None, 23), ("versus_sun", 2107, None, 3),
    ("stage_title", 2097, None, 3), ("stage_ball", 2097, None, 2), ("stage_sand", 2097, None, 58),
    ("stage_sky", 2111, None, 0),
];
/// Of DATA_CMN.AFS: what shines and burns.
#[rustfmt::skip]
const COMMON: &[Piece] = &[
    ("ball", 487, Some(0), 26), ("beam", 487, Some(0), 25), ("ball_red", 487, Some(0), 28),
    ("beam_red", 487, Some(0), 27), ("ball_green", 487, Some(0), 30), ("beam_green", 487, Some(0), 29),
    ("ball_pink", 487, Some(0), 32), ("beam_pink", 487, Some(0), 31),
    ("glow", 488, Some(2), 21), ("ring", 488, Some(2), 25), ("smoke", 488, Some(2), 30), ("aura", 488, Some(2), 20),
    ("aura_blue", 489, Some(2), 44), ("aura_red", 490, Some(2), 50), ("spark", 488, Some(2), 9),
];
/// The menu's photos of the arenas, by the converter's order of these; the one of no arena is for a random choice. Those
/// the menu has not are shown as the builder pictured them.
const STAGES: [(usize, &str); 13] = [
    (41, "stage_0"),
    (33, "stage_1"),
    (39, "stage_2"),
    (42, "stage_3"),
    (40, "stage_5"),
    (30, "stage_6"),
    (38, "stage_7"),
    (36, "stage_9"),
    (35, "stage_10"),
    (31, "stage_12"),
    (34, "stage_13"),
    (32, "stage_15"),
    (37, "stage_random"),
];

fn block(d: &[u8], at: Option<usize>) -> Result<Vec<Option<Image>>> {
    let mut d = d;
    if let Some(k) = at {
        d = amb(d).get(k).copied().context("no such pictures")?;
    }
    // An archive holds its pictures beside their layout.
    while is(d, b"#AMB") {
        d = amb(d).into_iter().find(|b| is(b, b"#AMT") || is(b, b"#AMB")).context("no pictures in an archive")?;
    }
    Ok(amt(d))
}
fn save(files: &dyn Vfs, name: &str, picture: Option<&Option<Image>>) -> Result<()> {
    let picture = picture.and_then(Option::as_ref).with_context(|| format!("no picture {name}"))?;
    files.write(&format!("pictures/{name}.png"), &glb::png(picture)?)
}

pub fn menus(english: &Afs, common: &Afs, files: &dyn Vfs) -> Result<()> {
    for (afs, list) in [(english, ENGLISH), (common, COMMON)] {
        let (mut at, mut open) = ((usize::MAX, None), vec![]);
        for &(name, entry, part, k) in list {
            if at != (entry, part) {
                open = block(&afs.get(entry)?, part).with_context(|| format!("entry {entry}"))?;
                at = (entry, part);
            }
            save(files, name, open.get(k))?;
        }
    }
    let photos = block(&english.get(2097)?, None)?;
    for (k, name) in STAGES {
        save(files, name, photos.get(k))?;
    }
    Ok(())
}
/// The faces of the menu's list, this many in a row.
const ROW: usize = 10;
const CELL: usize = 80;
pub struct Faces<'a> {
    pub common: &'a Afs<'a>,
    pub files: &'a dyn Vfs,
    list: Image,
}
impl<'a> Faces<'a> {
    pub fn new(common: &'a Afs<'a>, files: &'a dyn Vfs, count: usize) -> Self {
        let (w, h) = (ROW * CELL, count.div_ceil(ROW) * CELL);
        Self { common, files, list: Image { w, h, rgba: vec![0; w * h * 4] } }
    }
    /// A fighter's faces for the health bar, one for each form, and the menu's picture `bust`.
    pub fn add(&mut self, id: usize, (entry, list): (usize, &[usize]), bust: usize) -> Result<Vec<String>> {
        let all = block(&self.common.get(entry)?, None)?;
        let mut out = vec![];
        for (k, &n) in list.iter().enumerate() {
            let name = format!("face_{id}_{k}");
            // One is with others' faces: its entry and number.
            let other = if n >= 1000 { block(&self.common.get(n / 1000)?, None)? } else { vec![] };
            let face = if n >= 1000 { other.get(n % 1000) } else { all.get(n) };
            save(self.files, &name, face)?;
            if let Some(f) = face.and_then(Option::as_ref).filter(|f| k == 0 && f.w >= CELL && f.h >= CELL) {
                let (x, y) = (id % ROW * CELL, id / ROW * CELL);
                for line in 0..CELL {
                    let from = (line * f.w + (f.w - CELL) / 2) * 4;
                    let to = ((y + line) * self.list.w + x) * 4;
                    self.list.rgba[to..to + CELL * 4].copy_from_slice(&f.rgba[from..from + CELL * 4]);
                }
            }
            out.push(format!("pictures/{name}.png"));
        }
        let first = list.first().and_then(|k| all.get(*k));
        let big = if bust == 0 { vec![] } else { block(&self.common.get(bust)?, None)? };
        save(self.files, &format!("bust_{id}"), big.first().or(first))?;
        Ok(out)
    }
    pub fn finish(&self) -> Result<()> {
        self.files.write("pictures/roster.png", &glb::png(&self.list)?)
    }
}
