//! The native CLI and OpenKumite's WASI builder share one conversion.
mod moves;
mod pictures;
mod voices;
use anyhow::{Context, Result, ensure};
use ok_budokai3_converter::{arenas, disc::Disc, fighters, sound};
use ok_converter_common::io::Vfs;
use ok_converter_common::psx::{Pcm, flac};
use ok_pak_common::builder::{Game, Input, InputKind, Job, Out, Pak, PakBuilder, Part, Renamed, Sources};
use serde_json::{Value, json};

const LOGIC: &[u8] = include_bytes!("../logic/budokai3.wasm");
const MUSIC: &str = "music";
pub const FIGHTERS: usize = 47;
pub const ARENAS: usize = 16;
/// The songs' numbers in ADX_USA.AFS: the title's, the menus' and one for each arena.
/// The disc does not say which song is for what: they are taken in their order.
const SONGS: std::ops::Range<usize> = 123..123 + 2 + ARENAS;

pub const GAME: Game = Game {
    id: "budokai3",
    name: "Dragon Ball Z: Budokai 3",
    version: env!("CARGO_PKG_VERSION"),
    data: 2,
    stage: Some("ALPHA"),
    inputs: &[Input {
        id: "budokai3",
        name: "Dragon Ball Z: Budokai 3",
        about: "PlayStation 2, Europe (SLES-52730). Versus CPU, local versus, practice and motion gallery.",
        choose: "Choose a CHD or ISO, or a ZIP or 7z of the disc.",
        required: true,
        kind: InputKind::Image,
        types: &[],
        bytes: 1_062_000_000,
        optional: &[Part { id: MUSIC, name: "Music", bytes: 319_000_000 }],
    }],
};

/// What the game reads of the converter's files. Of the arenas: no loose objects, no world maps, and one of the five
/// areas that are the same.
fn wanted(path: &str) -> Option<String> {
    let (dir, file) = path.split_once('/')?;
    let id = file.split('.').next()?;
    let keep = dir != "arenas" || id.ends_with("_0") || matches!(id, "50_1" | "56_1" | "60_1");
    keep.then(|| path.to_owned())
}

pub struct Budokai3;

impl PakBuilder for Budokai3 {
    fn games(&self) -> &'static [Game] {
        &[GAME]
    }
    fn logic(&self) -> &'static [u8] {
        LOGIC
    }
    fn build(&self, game: &str, from: &Sources, job: &Job, out: &mut dyn Out) -> Result<()> {
        ensure!(game == GAME.id, "no game {game}");
        job.go()?;
        let disc = Disc::open(&job.disc(from, game)?)?;
        let common = disc.afs("USR/DATA_CMN.AFS")?;
        let music = !from.get(game).is_some_and(|s| s.skip.iter().any(|p| p == MUSIC));
        // The converter writes from several threads. Pak::take puts its files in order.
        let work = job.folder(game);
        let files = Renamed { to: &work, name: &wanted };
        let step = |text: &str| {
            (job.log)(&format!("[budokai3] {text}"));
            job.go()
        };
        step("Fighters")?;
        let mut cast: Vec<Value> = vec![];
        let mut numbers = std::collections::HashMap::new();
        for model in fighters(&common, &files)? {
            // Five of the story's characters have no fighting motions on the disc.
            if model["clips"].as_u64().is_none_or(|n| n < 60) {
                for file in [&model["file"], &model["thumb"]] {
                    files.remove_all(file.as_str().context("no file")?)?;
                }
                continue;
            }
            let file = model["file"].as_str().context("no file")?;
            let number: usize = file.trim_start_matches("fighters/").trim_end_matches(".glb").parse()?;
            numbers.insert(number, file.to_owned());
            // Later forms are not costumes to choose.
            let Some(forms) = moves::forms(number) else { continue };
            let part = json!({"file": model["file"], "thumb": model["thumb"], "forms": forms});
            match cast.last_mut().filter(|f| f["name"] == model["group"]).and_then(|f| f["models"].as_array_mut()) {
                Some(models) => models.push(part),
                None => cast.push(json!({"name": model["group"], "models": [part]})),
            }
        }
        ensure!(cast.len() == FIGHTERS, "Incomplete fighters");
        step("Moves")?;
        let get = |i: usize| common.get(i);
        let mut pictures = pictures::Faces::new(&common, &files, FIGHTERS);
        files.write("moves/common.json", moves::common(&get(moves::COMMON)?)?.to_string().as_bytes())?;
        for (id, fighter) in cast.iter_mut().enumerate() {
            let source =
                moves::SOURCES.iter().find(|s| fighter["name"] == s.name).context("a fighter without moves")?;
            let file = format!("moves/{id}.json");
            files.write(&file, moves::fighter(source, &get)?.to_string().as_bytes())?;
            let faces = pictures.add(id, source.faces, moves::BUSTS[id])?;
            fighter["moves"] = json!(file);
            for model in fighter["models"].as_array_mut().into_iter().flatten() {
                let forms: Vec<Value> = model["forms"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .enumerate()
                    .map(|(k, n)| {
                        let file = n.as_u64().and_then(|n| numbers.get(&(n as usize)));
                        json!({"file": file, "face": faces[k.min(faces.len() - 1)]})
                    })
                    .collect();
                model["forms"] = json!(forms);
            }
        }
        pictures.finish()?;
        step("Arenas")?;
        let mut places = arenas(&common, &files)?;
        places.retain(|a| a["file"].as_str().and_then(wanted).is_some());
        ensure!(places.len() == ARENAS, "Incomplete arenas");
        step("Pictures")?;
        pictures::menus(&disc.afs("USR/DATA_ENG.AFS")?, &common, &files)?;
        step("Sound")?;
        for (k, (rate, samples)) in sound::bank(&common.get(3939)?, &common.get(3938)?)?.into_iter().enumerate() {
            let pcm = Pcm { rate, channels: 1, samples };
            files.write(&format!("sfx/{k:02}.flac"), &flac(&pcm)?)?;
        }
        let english = disc.afs("USR/DATA_ENG.AFS")?;
        let mut banks = vec![("battle".to_owned(), voices::BATTLE)];
        for (fighter, entry) in cast.iter_mut().zip(voices::VOICES) {
            let name = format!("voice{entry}");
            fighter["voice"] = json!(name);
            if banks.iter().all(|b| b.1 != entry) {
                banks.push((name, entry));
            }
        }
        for (name, entry) in banks {
            for (n, (rate, samples)) in voices::bank(&english.get(entry)?)?.into_iter().enumerate() {
                if !samples.is_empty() {
                    files.write(&format!("{name}/{n:02}.flac"), &flac(&Pcm { rate, channels: 1, samples })?)?;
                }
            }
        }
        let mut songs = vec![];
        if music {
            step("Music")?;
            let streams = disc.afs("USR/ADX_USA.AFS")?;
            for n in SONGS {
                let (channels, rate, samples) = sound::adx(&streams.get(n)?)?;
                ensure!(channels == 2, "song {n} is not stereo");
                let file = format!("music/{n}.flac");
                files.write(&file, &flac(&Pcm { rate, channels: 2, samples })?)?;
                songs.push(file);
            }
        }
        let index = json!({"format": 2, "fighters": cast, "arenas": places, "music": songs});
        work.write("index.json", index.to_string().as_bytes())?;
        step("Writing the pak")?;
        let pak = Pak::new(&GAME, LOGIC, job, out)?;
        pak.take(&work)?;
        pak.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_game_reads_is_kept() {
        for path in ["fighters/264.glb", "arenas/44_0.png", "arenas/60_1.glb", "music/123.flac"] {
            assert_eq!(wanted(path).as_deref(), Some(path));
        }
        for path in ["arenas/44_1.glb", "arenas/62_1.glb", "arenas/60_2.glb", "arenas/3765.glb"] {
            assert_eq!(wanted(path), None, "{path}");
        }
    }
}
