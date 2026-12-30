//! Notebot: plays a song on the note blocks around you: exact instruments or any, transposing
//! notes out of range, tuning delay, a check after tuning, polyphony, looking at the block,
//! swing; it reads Open Note Block Studio files (`.nbs`) and text songs (`tick:note[:instrument]`
//! a line) from the data folder's `songs`.
//!
//! A note block is tuned by using it (each use raises it a step, 0 after 24) and played by
//! starting to dig it, which in survival only sounds it.

use crate::{
    module::{Category, Info},
    setting::Setting,
};
use std::collections::BTreeMap;

pub const ID: &str = "notebot";

pub fn info() -> Info {
    Info::new(ID, "Notebot", Category::World, "Plays songs on the note blocks around you.")
        .setting(Setting::text("song", "Song", "").help("A file in the songs folder, .songs lists them."))
        .setting(
            Setting::choice("instruments", "Instruments", &["exact", "any"], "exact")
                .help("Any: only the pitch must match."),
        )
        .setting(
            Setting::bool("transpose", "Transpose", true).help("Notes out of range moved by octaves, else left out."),
        )
        .setting(Setting::bool("polyphonic", "Chords", true))
        .setting(Setting::int("tune_delay", "Tuning delay", 3, 1, 20).unit(" ticks"))
        .setting(
            Setting::int("check_delay", "Check after tuning", 15, 5, 60)
                .unit(" ticks")
                .help("Raise it on a slow server."),
        )
        .setting(Setting::bool("loop", "Play again", false))
        .setting(Setting::bool("rotate", "Look at the block", false))
        .setting(Setting::bool("swing", "Swing", true))
}

/// The instruments by an `.nbs` file's number, named as the note block's `instrument` state.
pub const INSTRUMENTS: [&str; 16] = [
    "harp",
    "bass",
    "basedrum",
    "snare",
    "hat",
    "guitar",
    "flute",
    "bell",
    "chime",
    "xylophone",
    "iron_xylophone",
    "cow_bell",
    "didgeridoo",
    "bit",
    "banjo",
    "pling",
];

/// A note block's pitches: 0 (F#3) to 24 (F#5).
const PITCHES: i32 = 25;
/// An `.nbs` key of pitch 0.
const NBS_LOW: i32 = 33;
/// The most notes a song may have.
const MOST: usize = 100_000;

/// A note as the song has it: when (game ticks), the instrument, the pitch from F#3 (may be out
/// of a note block's range).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Raw {
    pub tick: u32,
    pub instrument: u8,
    pub pitch: i32,
}

/// What one note block must sound: an instrument (None: any) and a pitch 0..=24.
pub type Voice = (Option<u8>, u8);

/// The song as it will be played: per game tick, its voices (no voice twice).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    pub ticks: BTreeMap<u32, Vec<Voice>>,
}

impl Song {
    pub fn new(notes: &[Raw], any_instrument: bool, transpose: bool, polyphonic: bool) -> Self {
        let mut ticks: BTreeMap<u32, Vec<Voice>> = BTreeMap::new();
        for n in notes {
            let pitch = if (0..PITCHES).contains(&n.pitch) {
                n.pitch
            } else if !transpose {
                continue;
            } else if n.pitch < 0 {
                n.pitch.rem_euclid(12)
            } else {
                // The highest octave in range: 13..=24.
                (n.pitch - 13).rem_euclid(12) + 13
            };
            let voice = ((!any_instrument).then_some(n.instrument), pitch as u8);
            let at = ticks.entry(n.tick).or_default();
            if !at.contains(&voice) && (polyphonic || at.is_empty()) {
                at.push(voice);
            }
        }
        Self { ticks }
    }

    /// Every voice the song asks for, once, the most used first.
    pub fn voices(&self) -> Vec<Voice> {
        let mut used: BTreeMap<Voice, u32> = BTreeMap::new();
        for v in self.ticks.values().flatten() {
            *used.entry(*v).or_default() += 1;
        }
        let mut out: Vec<(Voice, u32)> = used.into_iter().collect();
        out.sort_by_key(|(v, n)| (u32::MAX - n, *v));
        out.into_iter().map(|(v, _)| v).collect()
    }

    pub fn end(&self) -> u32 {
        self.ticks.keys().next_back().copied().unwrap_or(0)
    }
}

/// A note block found nearby.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block {
    pub pos: [i32; 3],
    pub instrument: u8,
    pub note: u8,
}

/// Uses to take a block from `note` to `want`.
pub fn clicks(note: u8, want: u8) -> u8 {
    ((i32::from(want) - i32::from(note)).rem_euclid(PITCHES)) as u8
}

/// A block for each voice, those needing the fewest uses first; and how many voices got none.
pub fn assign(voices: &[Voice], blocks: &[Block]) -> (Vec<(Voice, [i32; 3])>, usize) {
    let mut free: Vec<Block> = blocks.to_vec();
    let mut out = Vec::new();
    let mut missing = 0;
    for &voice in voices {
        let best = free
            .iter()
            .enumerate()
            .filter(|(_, b)| voice.0.is_none_or(|i| i == b.instrument))
            .min_by_key(|(_, b)| (clicks(b.note, voice.1), b.pos))
            .map(|(i, _)| i);
        match best {
            Some(i) => out.push((voice, free.remove(i).pos)),
            None => missing += 1,
        }
    }
    (out, missing)
}

/// A song file: `.nbs`, or else the text form.
pub fn load(name: &str, bytes: &[u8]) -> Result<Vec<Raw>, String> {
    if name.to_ascii_lowercase().ends_with(".nbs") {
        nbs(bytes).ok_or_else(|| crate::lang::tr("The .nbs file is cut short or not one.").into_owned())
    } else {
        text(&String::from_utf8_lossy(bytes))
    }
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let (head, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(head)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
    fn u16(&mut self) -> Option<u16> {
        self.take(2).map(|b| u16::from_le_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> Option<u32> {
        self.take(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn skip_string(&mut self) -> Option<()> {
        let n = self.u32()?;
        self.take(n as usize).map(drop)
    }
}

/// Open Note Block Studio's format, the old one and versions 1 to 5.
fn nbs(bytes: &[u8]) -> Option<Vec<Raw>> {
    let mut r = Reader(bytes);
    // The old format starts with the song's length; the new one with zero, then its version.
    let version = if r.u16()? == 0 {
        let version = r.u8()?;
        r.u8()?; // vanilla instruments
        if version >= 3 {
            r.u16()?; // length
        }
        version
    } else {
        0
    };
    r.u16()?; // layers
    for _ in 0..4 {
        r.skip_string()?; // name, author, original author, description
    }
    // Hundredths of the song's ticks a second.
    let tempo = r.u16()?;
    if tempo == 0 {
        return None;
    }
    r.take(3)?; // auto-saving, its delay, time signature
    r.take(20)?; // minutes, clicks, blocks added and removed
    r.skip_string()?; // MIDI name
    if version >= 4 {
        r.take(4)?; // loop, its count and start
    }
    let mut out = Vec::new();
    let mut tick: i64 = -1;
    loop {
        let jump = r.u16()?;
        if jump == 0 {
            return Some(out);
        }
        tick += i64::from(jump);
        loop {
            if r.u16()? == 0 {
                break;
            }
            let instrument = r.u8()?;
            let key = r.u8()?;
            if version >= 4 {
                r.take(4)?; // velocity, panning, fine pitch
            }
            // A custom instrument has no note block.
            if usize::from(instrument) < INSTRUMENTS.len() {
                let game = (tick as f64 * 2000.0 / f64::from(tempo)).round();
                out.push(Raw {
                    tick: game.min(f64::from(u32::MAX)) as u32,
                    instrument,
                    pitch: i32::from(key) - NBS_LOW,
                });
                if out.len() > MOST {
                    return None;
                }
            }
        }
    }
}

/// Text songs: `tick:note` or `tick:note:instrument` a line, game ticks, notes 0..=24.
fn text(s: &str) -> Result<Vec<Raw>, String> {
    let mut out = Vec::new();
    for (n, line) in s.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("//") || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split(':').map(str::trim);
        let tick = parts.next().and_then(|p| p.parse::<u32>().ok());
        let pitch = parts.next().and_then(|p| p.parse::<i32>().ok()).filter(|p| (-100..200).contains(p));
        let instrument = match parts.next() {
            None => Some(0),
            Some(p) => p.parse::<u8>().ok().filter(|&i| usize::from(i) < INSTRUMENTS.len()),
        };
        let (Some(tick), Some(pitch), Some(instrument)) = (tick, pitch, instrument) else {
            return Err(crate::lang::trf("Line {n} is not tick:note[:instrument].", &[("n", &(n + 1).to_string())]));
        };
        out.push(Raw { tick, instrument, pitch });
        if out.len() > MOST {
            return Err(crate::lang::tr("The song is too long.").into_owned());
        }
    }
    Ok(out)
}

/// What the player is told is missing: the count of blocks per instrument the voices want and
/// `blocks` don't have.
pub fn wanted(voices: &[Voice], blocks: &[Block]) -> String {
    let mut need: BTreeMap<Option<u8>, i32> = BTreeMap::new();
    for v in voices {
        *need.entry(v.0).or_default() += 1;
    }
    for b in blocks {
        let key = if need.contains_key(&None) { None } else { Some(b.instrument) };
        if let Some(n) = need.get_mut(&key) {
            *n -= 1;
        }
    }
    need.into_iter()
        .filter(|(_, n)| *n > 0)
        .map(|(i, n)| {
            format!(
                "{n} {}",
                i.map_or_else(|| crate::lang::tr("note blocks"), |i| crate::lang::tr(INSTRUMENTS[usize::from(i)]))
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Where Notebot is.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Phase {
    /// Waiting to read the song and find the blocks.
    #[default]
    Idle,
    /// Tuning; ticks before the next use or check.
    Tuning(u32),
    /// Playing; the song tick.
    Playing(u32),
}

#[derive(Default)]
pub struct State {
    pub phase: Phase,
    pub song: Song,
    /// Each voice's block.
    pub blocks: Vec<(Voice, [i32; 3])>,
    /// Uses sent since the blocks were last read.
    pub used: bool,
    /// Where the next tuning use goes round the blocks.
    pub turn: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(tick: u32, instrument: u8, pitch: i32) -> Raw {
        Raw { tick, instrument, pitch }
    }

    #[test]
    fn songs_transpose_and_keep_voices_once() {
        let notes = [raw(0, 0, 5), raw(0, 0, 5), raw(0, 1, 30), raw(4, 0, -1)];
        let s = Song::new(&notes, false, true, true);
        assert_eq!(s.ticks[&0], vec![(Some(0), 5), (Some(1), 18)]);
        assert_eq!(s.ticks[&4], vec![(Some(0), 11)]);
        assert_eq!(Song::new(&notes, false, false, true).ticks.get(&4), None);
        assert_eq!(Song::new(&notes, true, true, false).ticks[&0], vec![(None, 5)]);
        assert_eq!(s.end(), 4);
        assert_eq!(s.voices()[0], (Some(0), 5));
    }

    #[test]
    fn blocks_go_to_the_voices_needing_fewest_uses() {
        let blocks = [
            Block { pos: [0, 0, 0], instrument: 0, note: 6 },
            Block { pos: [1, 0, 0], instrument: 0, note: 4 },
            Block { pos: [2, 0, 0], instrument: 1, note: 0 },
        ];
        let voices = [(Some(0), 5), (Some(0), 7), (Some(2), 0)];
        let (got, missing) = assign(&voices, &blocks);
        assert_eq!(got, vec![((Some(0), 5), [1, 0, 0]), ((Some(0), 7), [0, 0, 0])]);
        assert_eq!(missing, 1);
        assert_eq!(wanted(&voices, &blocks), "1 basedrum");
        assert_eq!(clicks(24, 1), 2);
        assert_eq!(clicks(3, 3), 0);
    }

    #[test]
    fn reads_both_formats() {
        assert_eq!(load("a.txt", b"# c\n0:5\n10:7:2\n"), Ok(vec![raw(0, 0, 5), raw(10, 2, 7)]));
        assert!(load("a.txt", b"0:x").is_err());
        // A version 5 file: tempo 10.00 ticks a second, notes at song ticks 0 and 5.
        let mut f = vec![0, 0, 5, 16, 6, 0, 1, 0];
        f.extend([0u8; 16]); // four empty strings
        f.extend(1000u16.to_le_bytes());
        f.extend([0u8; 3 + 20 + 4 + 4]);
        for (jump, key) in [(1u16, 33u8), (5, 45)] {
            f.extend(jump.to_le_bytes());
            f.extend(1u16.to_le_bytes());
            f.extend([4, key, 100, 100, 0, 0]);
            f.extend(0u16.to_le_bytes());
        }
        f.extend(0u16.to_le_bytes());
        assert_eq!(load("a.nbs", &f), Ok(vec![raw(0, 4, 0), raw(10, 4, 12)]));
        // Cut anywhere, it is refused and never panics.
        for n in 0..f.len() {
            assert!(load("a.nbs", &f[..n]).is_err(), "{n}");
        }
    }
}
