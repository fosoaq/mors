//! What the launcher reads of the game's folder (screenshots, the log) and of players (skin heads).

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

#[derive(Clone, Debug, PartialEq)]
pub struct Shot {
    pub path: PathBuf,
    pub name: String,
    pub modified: SystemTime,
    pub size: u64,
}

/// The instance's screenshots, newest first.
pub fn screenshots(instance_home: &Path) -> Vec<Shot> {
    let Ok(dir) = fs::read_dir(instance_home.join("screenshots")) else {
        return Vec::new();
    };
    let mut shots: Vec<Shot> = dir
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let ext = path.extension()?.to_str()?.to_ascii_lowercase();
            if ext != "png" && ext != "jpg" {
                return None;
            }
            let meta = e.metadata().ok()?;
            Some(Shot {
                name: path.file_name()?.to_string_lossy().into_owned(),
                modified: meta.modified().ok()?,
                size: meta.len(),
                path,
            })
        })
        .collect();
    shots.sort_by(|a, b| b.modified.cmp(&a.modified));
    shots
}

/// A screenshot's width over its height, read from its header (None: not a picture).
pub fn aspect(path: &Path) -> Option<f32> {
    let (w, h) = image::image_dimensions(path).ok()?;
    (h > 0).then(|| w as f32 / h as f32)
}

/// A copy of `shot` for the grid (JPEG, at most 1280 wide: sharp in a wide window on a Retina
/// screen), made once and kept in `cache`.
pub fn thumb(cache: &Path, shot: &Shot) -> Option<PathBuf> {
    let stem = shot.name.rsplit_once('.').map_or(shot.name.as_str(), |(s, _)| s);
    let out = cache.join(format!("{stem}-{}-w1280.jpg", shot.size));
    if out.is_file() {
        return Some(out);
    }
    let picture = image::open(&shot.path).ok()?;
    let small = if picture.width() > 1280 { picture.resize(1280, 1280, image::imageops::FilterType::Triangle) } else { picture };
    let small = small.to_rgb8();
    fs::create_dir_all(cache).ok()?;
    small.save_with_format(&out, image::ImageFormat::Jpeg).ok()?;
    Some(out)
}

/// Removes the grid's older, smaller copies (before 0.5.0 they were 480 wide).
pub fn clean_thumbs(cache: &Path) {
    let Ok(dir) = fs::read_dir(cache) else { return };
    for e in dir.flatten() {
        if !e.file_name().to_string_lossy().ends_with("-w1280.jpg") {
            let _ = fs::remove_file(e.path());
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Info,
    Warn,
    Error,
}

/// A log line's level, by the words Minecraft-style logs put in it.
pub fn level(line: &str) -> Level {
    let head: String = line.chars().take(80).collect::<String>().to_ascii_uppercase();
    if head.contains("ERROR") || head.contains("FATAL") || head.contains("PANIC") {
        Level::Error
    } else if head.contains("WARN") {
        Level::Warn
    } else {
        Level::Info
    }
}

/// The game's log file in the instance.
pub fn log_path(instance_home: &Path) -> PathBuf {
    instance_home.join("logs").join("latest.log")
}

/// Whether the game wrote its log after `then`: it got as far as starting. Until it does, the
/// file is the run before's.
pub fn wrote_log_since(instance_home: &Path, then: std::time::SystemTime) -> bool {
    fs::metadata(log_path(instance_home)).and_then(|m| m.modified()).is_ok_and(|at| at >= then)
}

/// The last `max` lines of the instance's log.
pub fn read_log(instance_home: &Path, max: usize) -> Vec<String> {
    let Ok(bytes) = fs::read(log_path(instance_home)) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(max)..].iter().map(|l| l.to_string()).collect()
}

/// A skin's head (face and hat layer), 8×8 scaled to 64×64 without smoothing, as PNG bytes.
pub fn head_from_skin(skin_png: &[u8]) -> Result<Vec<u8>, String> {
    let skin = image::load_from_memory_with_format(skin_png, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?
        .to_rgba8();
    if skin.width() < 64 || skin.height() < 32 {
        return Err("Not a skin.".into());
    }
    let mut head = image::RgbaImage::new(8, 8);
    for y in 0..8 {
        for x in 0..8 {
            let face = *skin.get_pixel(8 + x, 8 + y);
            let hat = *skin.get_pixel(40 + x, 8 + y);
            let a = hat[3] as u32;
            let mix = |f: u8, h: u8| ((h as u32 * a + f as u32 * (255 - a)) / 255) as u8;
            head.put_pixel(x, y, image::Rgba([mix(face[0], hat[0]), mix(face[1], hat[1]), mix(face[2], hat[2]), 255]));
        }
    }
    let big = image::imageops::resize(&head, 64, 64, image::imageops::FilterType::Nearest);
    let mut out = Vec::new();
    big.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

/// The account's head, from the launcher's cache when it is younger than a day, else from
/// Mojang's session server (the profile names the skin's address on textures.minecraft.net).
pub fn head(cache: &Path, uuid: &str) -> Option<Vec<u8>> {
    let uuid: String = uuid.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if uuid.len() != 32 {
        return None;
    }
    let file = cache.join(format!("{uuid}.png"));
    let fresh = fs::metadata(&file)
        .and_then(|m| m.modified())
        .is_ok_and(|m| m.elapsed().is_ok_and(|age| age < Duration::from_secs(86_400)));
    if fresh {
        if let Ok(bytes) = fs::read(&file) {
            return Some(bytes);
        }
    }
    match skin(cache, &uuid).and_then(|s| head_from_skin(&s).ok()) {
        Some(bytes) => {
            let _ = fs::create_dir_all(cache);
            let _ = fs::write(&file, &bytes);
            Some(bytes)
        }
        None => fs::read(&file).ok(),
    }
}

/// The account's skin (PNG), from the cache when younger than a day, else from Mojang.
pub fn skin(cache: &Path, uuid: &str) -> Option<Vec<u8>> {
    let uuid: String = uuid.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    let file = cache.join(format!("{uuid}-skin.png"));
    let fresh = fs::metadata(&file)
        .and_then(|m| m.modified())
        .is_ok_and(|m| m.elapsed().is_ok_and(|age| age < Duration::from_secs(86_400)));
    if fresh {
        if let Ok(bytes) = fs::read(&file) {
            return Some(bytes);
        }
    }
    match fetch_skin(&uuid) {
        Some(bytes) => {
            let _ = fs::create_dir_all(cache);
            let _ = fs::write(&file, &bytes);
            Some(bytes)
        }
        None => fs::read(&file).ok(),
    }
}

thread_local! {
    static SLIM: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the account's skin has slim arms (as Mojang's profile said when it was fetched).
/// The skin kept from last time, however old (shown at once while a fresh one comes).
pub fn skin_kept(cache: &Path, uuid: &str) -> Option<Vec<u8>> {
    let uuid: String = uuid.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    fs::read(cache.join(format!("{uuid}-skin.png"))).ok()
}

pub fn skin_slim(cache: &Path, uuid: &str) -> bool {
    let uuid: String = uuid.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    cache.join(format!("{uuid}-slim")).is_file()
}

fn fetch_skin(uuid: &str) -> Option<Vec<u8>> {
    use base64_lite::decode;
    #[derive(serde::Deserialize)]
    struct Profile {
        properties: Vec<Property>,
    }
    #[derive(serde::Deserialize)]
    struct Property {
        name: String,
        value: String,
    }
    let agent = crate::net::agent(ureq::AgentBuilder::new().timeout(Duration::from_secs(8))).ok()?;
    let profile: Profile = agent
        .get(&format!("https://sessionserver.mojang.com/session/minecraft/profile/{uuid}"))
        .call()
        .ok()?
        .into_json()
        .ok()?;
    let textures = profile.properties.iter().find(|p| p.name == "textures")?;
    let json: serde_json::Value = serde_json::from_slice(&decode(&textures.value)?).ok()?;
    let url = json["textures"]["SKIN"]["url"].as_str()?;
    // Slim arms: noted beside the cached skin for the Wardrobe's player.
    if json["textures"]["SKIN"]["metadata"]["model"].as_str() == Some("slim") {
        SLIM.with(|s| s.set(true));
    } else {
        SLIM.with(|s| s.set(false));
    }
    // Only Mojang's own texture host.
    if !url.starts_with("http://textures.minecraft.net/") && !url.starts_with("https://textures.minecraft.net/") {
        return None;
    }
    let url = url.replacen("http://", "https://", 1);
    let mut skin = Vec::new();
    std::io::Read::read_to_end(
        &mut std::io::Read::take(agent.get(&url).call().ok()?.into_reader(), 1 << 20),
        &mut skin,
    )
    .ok()?;
    Some(skin)
}

/// Standard base64 (a server's picture, Mojang's profile properties).
pub fn base64(text: &str) -> Option<Vec<u8>> {
    base64_lite::decode(text)
}

/// Standard base64, enough for Mojang's profile properties.
mod base64_lite {
    pub fn decode(text: &str) -> Option<Vec<u8>> {
        let mut out = Vec::with_capacity(text.len() * 3 / 4);
        let (mut buf, mut bits) = (0u32, 0u32);
        for c in text.bytes() {
            let v = match c {
                b'A'..=b'Z' => c - b'A',
                b'a'..=b'z' => c - b'a' + 26,
                b'0'..=b'9' => c - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                b'=' | b'\n' | b'\r' => continue,
                _ => return None,
            } as u32;
            buf = buf << 6 | v;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push((buf >> bits) as u8);
                buf &= (1 << bits) - 1;
            }
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_levels_from_the_line_head() {
        assert_eq!(level("[10:00:00] [Render thread/WARN]: low memory"), Level::Warn);
        assert_eq!(level("[10:00:00] [main/ERROR]: crashed"), Level::Error);
        assert_eq!(level("[10:00:00] [main/INFO]: hello"), Level::Info);
        assert_eq!(level("thread 'main' panicked at src/x.rs"), Level::Error);
    }

    #[test]
    fn base64_decodes() {
        assert_eq!(base64_lite::decode("TW9ycw==").unwrap(), b"Mors");
        assert_eq!(base64_lite::decode("eyJhIjoxfQ").unwrap(), b"{\"a\":1}");
    }

    #[test]
    fn a_head_is_the_face_under_its_hat() {
        let mut skin = image::RgbaImage::from_pixel(64, 64, image::Rgba([0, 0, 0, 0]));
        for y in 8..16 {
            for x in 8..16 {
                skin.put_pixel(x, y, image::Rgba([200, 100, 50, 255]));
            }
        }
        skin.put_pixel(40, 8, image::Rgba([0, 0, 255, 255]));
        let mut png = Vec::new();
        skin.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let head = image::load_from_memory(&head_from_skin(&png).unwrap()).unwrap().to_rgba8();
        assert_eq!(head.dimensions(), (64, 64));
        assert_eq!(*head.get_pixel(0, 0), image::Rgba([0, 0, 255, 255]));
        assert_eq!(*head.get_pixel(63, 63), image::Rgba([200, 100, 50, 255]));
    }
}
