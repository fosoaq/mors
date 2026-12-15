//! The skin file the game's helper writes for its windows: `skins/<who>.skin` in the shared folder,
//! one byte (1 = slim arms, 0 = wide), then 64 × 64 RGBA pixels. A real skin when there is one, else
//! a plain figure drawn here from the name (no Mojang texture), so an offline account has a face too.

use crate::{cosmetics, game, home::Home};
use std::{
    fs,
    path::Path,
    time::{Duration, SystemTime},
};

/// 64 × 64 RGBA pixels.
pub const SIZE: usize = 64 * 64 * 4;

/// A real skin is asked for at most this often for each account.
const ASK_EVERY: Duration = Duration::from_secs(3600);

/// A name or 32 hex digits, safe as a file name; lowercase.
pub fn who(text: &str) -> Result<String, String> {
    let ok = !text.is_empty() && text.len() <= 32 && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if ok { Ok(text.to_ascii_lowercase()) } else { Err("Give a UUID of 32 hex digits or an offline name.".into()) }
}

fn is_uuid(who: &str) -> bool {
    who.len() == 32 && who.chars().all(|c| c.is_ascii_hexdigit())
}

fn fnv(text: &str) -> u32 {
    text.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
}

fn hsl(h: f32, s: f32, l: f32) -> [u8; 3] {
    let c = (1. - (2. * l - 1.).abs()) * s;
    let x = c * (1. - ((h / 60.) % 2. - 1.).abs());
    let m = l - c / 2.;
    let (r, g, b) = match (h / 60.) as u32 {
        0 => (c, x, 0.),
        1 => (x, c, 0.),
        2 => (0., c, x),
        3 => (0., x, c),
        4 => (x, 0., c),
        _ => (c, 0., x),
    };
    [r, g, b].map(|v| ((v + m) * 255.).round() as u8)
}

fn fill(px: &mut [u8], x: usize, y: usize, w: usize, h: usize, c: [u8; 3]) {
    for yy in y..y + h {
        for xx in x..x + w {
            let i = (yy * 64 + xx) * 4;
            px[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
}

/// A plain figure: skin, hair, shirt and trousers picked by the name; the slim flag too.
pub fn figure(name: &str) -> (Vec<u8>, bool) {
    let h = fnv(&name.to_ascii_lowercase());
    let tones = [[0xf0, 0xc8, 0xa0], [0xd9, 0xa3, 0x7c], [0xb9, 0x84, 0x5c], [0x8d, 0x5a, 0x3b]];
    let hairs = [[0x2b, 0x1d, 0x14], [0x5a, 0x3a, 0x1e], [0xc9, 0xa0, 0x4a], [0x1c, 0x1c, 0x22], [0x8a, 0x3a, 0x22]];
    let tone = tones[(h & 3) as usize];
    let hair = hairs[(h >> 2) as usize % hairs.len()];
    let shirt = hsl((h >> 8) as f32 % 360., 0.45, 0.45);
    let trousers = hsl(((h >> 8) as f32 + 180.) % 360., 0.30, 0.28);
    let mut p = vec![0u8; SIZE];
    // Head (the top and the back are hair; the face's top two rows too), eyes and mouth.
    fill(&mut p, 0, 0, 32, 16, tone);
    fill(&mut p, 8, 0, 8, 8, hair);
    fill(&mut p, 24, 8, 8, 8, hair);
    fill(&mut p, 8, 8, 8, 2, hair);
    for (x, y, c) in [(10, 12, [0x22, 0x2a, 0x4a]), (13, 12, [0x22, 0x2a, 0x4a]), (11, 14, [0x9a, 0x5a, 0x4a]), (12, 14, [0x9a, 0x5a, 0x4a])] {
        fill(&mut p, x, y, 1, 1, c);
    }
    // Body and arms (sleeves down to the hands), legs.
    fill(&mut p, 16, 16, 24, 16, shirt);
    fill(&mut p, 40, 16, 16, 16, tone);
    fill(&mut p, 32, 48, 16, 16, tone);
    for (x, y) in [(40, 16), (32, 48)] {
        fill(&mut p, x, y, 16, 8, shirt);
    }
    fill(&mut p, 0, 16, 16, 16, trousers);
    fill(&mut p, 16, 48, 16, 16, trousers);
    (p, h >> 20 & 1 == 1)
}

/// The account's own skin, 64 × 64, with whether its arms are slim: from Mojang through the proxy in
/// use, at most once an hour (what is kept answers meanwhile).
fn real(home: &Home, uuid: &str) -> Option<(Vec<u8>, bool)> {
    let cache = home.root.join("heads");
    let tried = cache.join(format!("{uuid}-tried"));
    let recent = fs::metadata(&tried).and_then(|m| m.modified()).is_ok_and(|t| SystemTime::now().duration_since(t).is_ok_and(|age| age < ASK_EVERY));
    let png = if recent {
        game::skin_kept(&cache, uuid)
    } else {
        let _ = fs::create_dir_all(&cache);
        let _ = fs::write(&tried, b"");
        game::skin(&cache, uuid)
    }?;
    Some((cosmetics::skin_texture(&png)?.rgba, game::skin_slim(&cache, uuid)))
}

/// The file's content for `who`.
pub fn content(home: &Home, who: &str) -> Vec<u8> {
    let (pixels, slim) = if is_uuid(who) { real(home, who).unwrap_or_else(|| figure(who)) } else { figure(who) };
    let mut out = Vec::with_capacity(1 + SIZE);
    out.push(u8::from(slim));
    out.extend_from_slice(&pixels);
    out
}

/// Writes `skins/<who>.skin` in the shared folder, whole or not at all.
pub fn write(home: &Home, shared_dir: &Path, who: &str) -> Result<(), String> {
    let who = self::who(who)?;
    let dir = shared_dir.join("skins");
    fs::create_dir_all(&dir).map_err(|e| format!("The skins folder was not made: {e}"))?;
    let tmp = dir.join(format!(".{who}.skin.{}", std::process::id()));
    let file = dir.join(format!("{who}.skin"));
    fs::write(&tmp, content(home, &who)).and_then(|()| fs::rename(&tmp, &file)).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("The skin was not written: {e}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_figure_is_whole_and_follows_its_name() {
        let (a, _) = figure("Steve_1");
        assert_eq!(a.len(), SIZE);
        assert_eq!(a, figure("steve_1").0, "the case of a name does not matter");
        assert_ne!(a, figure("Alex_2").0);
        assert_eq!(a[(12 * 64 + 8) * 4 + 3], 255, "the face is opaque");
    }

    #[test]
    fn who_is_a_safe_file_name() {
        assert_eq!(who("Ab_9").unwrap(), "ab_9");
        assert!(who("../x").is_err() && who("").is_err() && who("a b").is_err());
    }

    #[test]
    fn an_offline_name_writes_a_file_of_the_right_size() {
        let dir = std::env::temp_dir().join(format!("mors-skin-test-{}", std::process::id()));
        let home = Home::at(dir.join("home"));
        write(&home, &dir, "Nick_1").unwrap();
        let bytes = fs::read(dir.join("skins/nick_1.skin")).unwrap();
        assert_eq!(bytes.len(), 1 + SIZE);
        assert!(bytes[0] <= 1);
        let _ = fs::remove_dir_all(dir);
    }
}
