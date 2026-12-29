//! What the disc knows of each fighter's fight: the commands (`#BCM`), the moves and their hits (`#BSK`).
use crate::FIGHTERS;
use anyhow::{Context, Result, ensure};
use ok_budokai3_converter::formats::{amb, is};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The pack every fighter shares.
pub const COMMON: usize = 165;

/// Of a fighter: the disc's entry with the commands, those with the moves (a later one gives what an earlier one has
/// not), and the entry of the health bar's faces with one for each form.
pub struct Source {
    pub name: &'static str,
    pub commands: usize,
    pub packs: &'static [usize],
    pub faces: (usize, &'static [usize]),
}
/// The big picture of each in the menu: the entry of DATA_CMN.AFS, in the order of `SOURCES`. The two fat ones have only a face.
pub const BUSTS: [usize; FIGHTERS] = [
    1449, 1451, 1453, 1472, 1456, 3849, 1464, 1462, 1463, 1471, 1460, 1461, 1465, 1457, 1474, 1467, 1466, 1445, 0,
    1478, 1411, 1408, 1406, 3875, 1443, 1398, 1413, 1414, 1475, 0, 1428, 1439, 1438, 1442, 1431, 1441, 1444, 1473,
    1435, 1427, 1423, 1432, 1440, 1436, 1415, 1480, 1433,
];
const fn of(
    name: &'static str,
    commands: usize,
    packs: &'static [usize],
    entry: usize,
    faces: &'static [usize],
) -> Source {
    Source { name, commands, packs, faces: (entry, faces) }
}
#[rustfmt::skip]
pub const SOURCES: &[Source] = &[
    of("Android 16", 72, &[74], 442, &[0]), of("Android 17", 77, &[79], 443, &[0]),
    of("Android 18", 83, &[85], 443, &[1]), of("Omega Shenron", 88, &[90], 445, &[0]),
    of("Dr. Gero (Android 20)", 93, &[95], 446, &[0]), of("Bardock", 101, &[103], 447, &[0]),
    of("Super Buu (Gohan absorbed)", 135, &[139, 140], 451, &[3]),
    of("Super Buu (Gotenks absorbed)", 135, &[138, 140], 451, &[2]),
    of("Super Buu (Piccolo absorbed)", 135, &[137, 140], 451, &[1]), of("Broly", 123, &[127], 449, &[0, 1]),
    of("Majin Buu", 130, &[132], 450, &[0]), of("Super Buu", 135, &[140], 451, &[0]),
    of("Kid Buu", 143, &[145], 452, &[0]), of("Cell", 152, &[159], 453, &[0, 1, 2]),
    of("Cell Jr.", 162, &[164], 454, &[0]), of("Cooler", 172, &[175], 455, &[0, 1]),
    of("Dabura", 178, &[180], 456, &[0]), of("Frieza", 194, &[202], 458, &[0, 1, 2, 3, 4]),
    of("Fat Gogeta", 222, &[224], 460, &[2]), of("Gogeta", 222, &[224], 460, &[3]),
    of("Gohan", 231, &[234], 461, &[0, 1]), of("Teen Gohan", 241, &[245], 462, &[0, 1, 2]),
    of("Kid Gohan", 249, &[251], 463, &[0]), of("Kid Goku", 254, &[256], 464, &[0]),
    of("Captain Ginyu", 260, &[262], 465, &[0]), of("Goku", 282, &[286], 466, &[0, 1, 2, 3, 4, 5]),
    of("Great Saiyaman", 289, &[291], 467, &[0]), of("Goten", 296, &[298], 468, &[0, 1]),
    of("Gotenks", 311, &[314], 469, &[3, 4, 5]), of("Fat Gotenks", 311, &[314], 469, &[2]),
    of("Krillin", 324, &[327], 470, &[0]), of("Kibito Kai", 330, &[332, 337], 471, &[1]),
    of("Supreme Kai", 335, &[337], 471, &[0]), of("Nappa", 341, &[343], 473, &[0]),
    of("Piccolo", 347, &[350], 474, &[0]), of("Raditz", 354, &[356], 475, &[0]),
    of("Recoome", 360, &[362], 476, &[0]), of("Saibaman", 365, &[367], 477, &[0]),
    of("Hercule", 371, &[374], 478, &[0]), of("Kid Trunks", 379, &[381], 479, &[0, 1]),
    of("Trunks", 386, &[389], 480, &[0, 1]), of("Tien", 392, &[394], 481, &[0]), of("Uub", 397, &[399], 482, &[0]),
    of("Videl", 402, &[404], 483, &[0]), of("Vegeta", 420, &[425], 484, &[0, 1, 4, 459_003]),
    of("Vegito", 433, &[434], 485, &[2, 3]), of("Yamcha", 438, &[440], 486, &[0]),
];
/// A costume's models in the order the fighter transforms. All others stay as they are.
const FORMS: &[&[usize]] = &[
    &[119, 120],
    &[121, 122],
    &[146, 147, 148],
    &[149, 150, 151],
    &[166, 167],
    &[169, 170],
    &[181, 182, 183, 184, 185],
    &[187, 188, 189, 190, 191],
    &[225, 226],
    &[228, 229],
    &[235, 236, 237],
    &[238, 239, 240],
    &[264, 265, 266, 267, 268, 269],
    &[270, 271, 272, 273, 274, 275],
    &[276, 277, 278, 279, 280],
    &[292, 293],
    &[294, 295],
    &[299, 300, 301],
    &[302, 303, 304],
    &[375, 376],
    &[377, 378],
    &[382, 383],
    &[384, 385],
    &[406, 407, 409, 408],
    &[410, 411, 413, 412],
    &[414, 415, 416],
    &[417, 418, 419],
    &[428, 429],
    &[430, 431],
];
/// The models a costume goes through, or nothing where it is another's later form.
pub fn forms(model: usize) -> Option<Vec<usize>> {
    match FORMS.iter().find(|f| f.contains(&model)) {
        Some(f) => (f[0] == model).then(|| f.to_vec()),
        None => Some(vec![model]),
    }
}

fn half(d: &[u8], o: usize) -> Result<u16> {
    Ok(u16::from_le_bytes(d.get(o..o + 2).context("short move data")?.try_into()?))
}
fn word(d: &[u8], o: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(d.get(o..o + 4).context("short move data")?.try_into()?) as usize)
}
fn float(d: &[u8], o: usize) -> Result<f32> {
    Ok(f32::from_bits(word(d, o)? as u32))
}
pub fn block<'a>(pack: &'a [u8], magic: &[u8; 4]) -> Result<&'a [u8]> {
    amb(pack).into_iter().find(|b| is(b, magic)).context("no such block")
}

/// The commands: a tree of what to press, and when, after what. Six words tell all that this game uses.
pub fn commands(d: &[u8]) -> Result<Vec<Value>> {
    ensure!(is(d, b"#BCM"), "not a command list");
    let roots = (0x50..word(d, 0x50)?).step_by(4).map(|o| word(d, o)).collect::<Result<Vec<_>>>()?;
    roots.into_iter().filter(|o| *o != 0).map(|o| command(d, o, 0)).collect()
}
fn command(d: &[u8], o: usize, deep: usize) -> Result<Value> {
    ensure!(deep < 24, "endless commands");
    let h = |i: usize| half(d, o + i * 2);
    // Its followers are as many as it says.
    let next = (0..usize::from(h(7)?))
        .map(|k| command(d, word(d, o + 0x40 + k * 4)?, deep + 1))
        .collect::<Result<Vec<_>>>()?;
    Ok(json!({
        "way": h(0)?, "buttons": h(1)?, "from": h(2)?, "to": h(3)?, "flags": h(4)?, "state": h(6)?,
        "skill": h(8)?, "cost": h(9)?, "ground": h(12)?, "air": h(13)?, "next": next,
    }))
}

/// The moves by number: the motion, how long it is, its hits, slides and speeds, and what is heard and seen.
fn moves(d: &[u8], sets: &[&str; 6], hits: usize, out: &mut BTreeMap<usize, Value>) -> Result<()> {
    ensure!(is(d, b"#BSK"), "not a move list");
    for id in 0..word(d, 0x10)? {
        let o = word(d, 0x20 + id * 4)?;
        if o == 0 || out.contains_key(&id) {
            continue;
        }
        let set = sets.get(usize::from(half(d, o + 2)?)).filter(|s| !s.is_empty()).context("unknown motion set")?;
        let mut m = json!({"clip": format!("{set} {:03}", half(d, o)?)});
        let (count, list) = (word(d, o + 0x28)?, word(d, o + 0x2c)?);
        for t in 0..count {
            let (kind, keys, at) = (half(d, list + t * 8)?, half(d, list + t * 8 + 2)?, word(d, list + t * 8 + 4)?);
            let keys: Vec<usize> = (0..usize::from(keys)).map(|k| at + k * 16).collect();
            let mut values = vec![];
            for (n, &k) in keys.iter().enumerate() {
                let frame = half(d, k)?;
                match kind {
                    0 if n == 0 => m["cancel"] = json!(frame),
                    0 => m["end"] = json!(frame),
                    // A hit's end is a key of its own.
                    1 if word(d, k + 4)? < 0x1000 && k + 32 <= d.len() => values.push(json!({
                        "from": frame, "to": keys.get(n + 1).map_or(Ok(frame + 3), |k| half(d, *k))?,
                        "hit": hits + word(d, k + 4)?, "flags": half(d, k + 8)?, "bone": half(d, k + 10)?,
                        "size": d[k + 12],
                    })),
                    3 | 4 => values.push(json!([frame, float(d, k + 4)?])),
                    7 => values.push(json!([frame, word(d, k + 4)?, word(d, k + 8)?])),
                    _ => {}
                }
            }
            let name = match kind {
                1 => "hits",
                3 => "slides",
                4 => "speeds",
                7 => "cues",
                _ => continue,
            };
            m[name] = json!(values);
        }
        out.insert(id, m);
    }
    Ok(())
}
/// What each hit does: a row for each state of who it meets, of damage, reaction, motion and two measures.
fn hits(d: &[u8]) -> Result<Vec<Value>> {
    let (count, at) = (word(d, 0x18)?, word(d, 0x1c)?);
    let row = |o: usize| -> Result<Value> {
        Ok(json!([half(d, o)?, half(d, o + 4)?, half(d, o + 6)? as i16, float(d, o + 8)?, float(d, o + 12)?]))
    };
    (0..count.min(d.len().saturating_sub(at) / 128))
        .map(|k| Ok(json!((0..8).map(|r| row(at + k * 128 + r * 16)).collect::<Result<Vec<_>>>()?)))
        .collect()
}

pub fn common(pack: &[u8]) -> Result<Value> {
    let mut out = BTreeMap::new();
    let d = block(pack, b"#BSK")?;
    moves(d, &["Common Main", "Common Main", "Common Shared", "", "", ""], 0, &mut out)?;
    Ok(json!({"commands": [], "moves": out, "hits": hits(d)?}))
}
/// `get` reads an entry of DATA_CMN.AFS.
pub fn fighter(s: &Source, get: &dyn Fn(usize) -> Result<Vec<u8>>) -> Result<Value> {
    let (mut list, mut table) = (BTreeMap::new(), vec![]);
    for &pack in s.packs {
        let pack = get(pack)?;
        let d = block(&pack, b"#BSK")?;
        // The three that share Super Buu's motions have few of their own, and those are the converter's first set.
        let main = if s.name.ends_with("absorbed)") { "Main 2" } else { "Main" };
        moves(d, &["Common Main", "Common Main", "Common Shared", main, main, "Main"], table.len(), &mut list)?;
        table.extend(hits(d)?);
    }
    Ok(json!({"commands": commands(block(&get(s.commands)?, b"#BCM")?)?, "moves": list, "hits": table}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_costume_transforms_in_order_and_later_forms_are_no_costumes() {
        assert_eq!(forms(410), Some(vec![410, 411, 413, 412]));
        assert_eq!(forms(413), None);
        assert_eq!(forms(70), Some(vec![70]));
    }
    #[test]
    fn a_command_tree_is_read() -> Result<()> {
        let mut d = vec![0u8; 0x60 + 0x44 + 0x40];
        d[..4].copy_from_slice(b"#BCM");
        let mut put = |o: usize, v: u32| d[o..o + 4].copy_from_slice(&v.to_le_bytes());
        put(0x50, 0x60);
        put(0x60, 0x0001_0000);
        put(0x60 + 12, 0x0001_0001); // on the ground, one follower
        put(0x60 + 24, 0x0300_0200);
        put(0x60 + 0x40, 0xa4);
        put(0xa4, 0x0002_0001);
        put(0xa4 + 4, 0x0014_000c);
        let list = commands(&d)?;
        assert_eq!((list.len(), &list[0]["ground"], &list[0]["air"]), (1, &json!(0x200), &json!(0x300)));
        assert_eq!((&list[0]["next"][0]["way"], &list[0]["next"][0]["to"]), (&json!(1), &json!(20)));
        assert!(commands(&d[..0x90]).is_err());
        Ok(())
    }
}
