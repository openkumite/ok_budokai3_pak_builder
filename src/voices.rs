//! The sounds of a fight and each fighter's voice, from the banks of the disc's English part.
use crate::FIGHTERS;
use anyhow::{Context as _, Result};
use ok_budokai3_converter::sound;

/// The bank of blows, energy and steps.
pub const BATTLE: usize = 31;
/// The voice of each, in the order of the cast: the entry of DATA_ENG.AFS. All that Super Buu has absorbed speak
/// as he does, and the two Supreme Kais are one.
pub const VOICES: [usize; FIGHTERS] = [
    6, 8, 10, 12, 14, 16, 24, 24, 24, 20, 22, 24, 26, 28, 30, 33, 35, 37, 43, 43, 47, 49, 51, 53, 55, 57, 59, 61, 63,
    63, 67, 69, 69, 71, 73, 75, 77, 79, 81, 83, 85, 87, 89, 91, 93, 95, 99,
];
/// The sounds of one voice in a fusion's bank, which holds two: they speak together.
const ONE: usize = 55;
/// The volume of a full one.
const FULL: i32 = 127;

fn long(d: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?) as usize)
}

/// Rate and samples of each cue's sound, as loud as the bank says; one that is not there is empty.
pub fn bank(d: &[u8]) -> Result<Vec<(u32, Vec<i16>)>> {
    let part = |n: usize| {
        let from = long(d, 0x20 + n * 16)?;
        d.get(from..from + long(d, 0x24 + n * 16)?)
    };
    let (body, head) = part(0).zip(part(1)).context("not a bank's file")?;
    let samples = sound::bank(head, body)?;
    let notes = head.windows(8).position(|w| w == b"IECSbteS").context("a bank without notes")?;
    let count = usize::from(*head.get(notes + 0x22).context("a short bank")?) + 1;
    let mut out: Vec<(u32, Vec<i16>)> = (0..count)
        .map(|n| {
            let note = head.get(notes + 0x24 + n * 50..).filter(|n| n.len() > 3)?;
            let (rate, pcm) = samples.get(usize::from(u16::from_le_bytes([note[0], note[1]])))?;
            // Silence stands for a sound that was taken out.
            let loud = pcm.len() > 300;
            let volume = i32::from(note[3]);
            Some((*rate, pcm.iter().filter(|_| loud).map(|s| (i32::from(*s) * volume / FULL) as i16).collect()))
        })
        .map(Option::unwrap_or_default)
        .collect();
    if count == 2 * ONE {
        let second = out.split_off(count / 2);
        for (a, b) in out.iter_mut().zip(second) {
            if a.1.len() < b.1.len() {
                a.1.resize(b.1.len(), 0);
            }
            a.0 = a.0.max(b.0);
            a.1.iter_mut()
                .zip(b.1)
                .for_each(|(a, b)| *a = (i32::from(*a) * 3 / 4 + i32::from(b) * 3 / 4).clamp(-32768, 32767) as i16);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_bank_is_an_error() {
        assert!(bank(&[]).is_err() && bank(&[0xff; 80]).is_err() && bank(&[0; 200]).is_err());
        assert!(VOICES.iter().all(|v| *v != BATTLE && *v < 100));
    }
}
