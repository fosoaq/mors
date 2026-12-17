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

/// When the instance's screenshots folder last gained or lost a file: one look at the folder, so
/// it can be asked often.
pub fn screenshots_stamp(instance_home: &Path) -> Option<SystemTime> {
    fs::metadata(instance_home.join("screenshots")).and_then(|m| m.modified()).ok()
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
    let small = if picture.width() > 1280 { picture.thumbnail(1280, 1280) } else { picture };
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

/// The instance's log followed as it grows: each read gives only the lines written since the last.
pub struct LogTail {
    path: PathBuf,
    at: u64,
    /// The end of the file that is not a whole line yet.
    half: Vec<u8>,
    /// The file's first bytes: others mean the game started a new log.
    head: Vec<u8>,
}

impl LogTail {
    pub fn new(instance_home: &Path) -> LogTail {
        LogTail { path: log_path(instance_home), at: 0, half: Vec::new(), head: Vec::new() }
    }

    /// The new lines, and whether they are a whole new log (the first read, or the game started
    /// again). None: nothing new.
    pub fn read(&mut self) -> Option<(bool, Vec<String>)> {
        use std::io::{Read, Seek, SeekFrom};
        let mut file = fs::File::open(&self.path).ok()?;
        let len = file.metadata().ok()?.len();
        if len == self.at && self.at > 0 {
            return None;
        }
        let mut head = vec![0u8; self.head.len().max(64).min(len as usize)];
        file.read_exact(&mut head).ok()?;
        let whole = self.at == 0 || len < self.at || !head.starts_with(&self.head);
        if whole {
            (self.at, self.half) = (0, Vec::new());
            self.head = head;
        }
        file.seek(SeekFrom::Start(self.at)).ok()?;
        let mut bytes = std::mem::take(&mut self.half);
        self.at += file.read_to_end(&mut bytes).ok()? as u64;
        let end = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
        self.half = bytes.split_off(end);
        let lines: Vec<String> = String::from_utf8_lossy(&bytes).lines().map(str::to_owned).collect();
        (whole || !lines.is_empty()).then_some((whole, lines))
    }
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
    fn the_log_is_read_as_it_grows() {
        let dir = std::env::temp_dir().join(format!("mors-tail-{}", std::process::id()));
        fs::create_dir_all(dir.join("logs")).unwrap();
        let write = |text: &str| fs::write(log_path(&dir), text).unwrap();
        let some = |whole: bool, lines: &[&str]| Some((whole, lines.iter().map(|l| l.to_string()).collect::<Vec<_>>()));
        let mut tail = LogTail::new(&dir);
        write("one\ntwo\nthr");
        assert_eq!(tail.read(), some(true, &["one", "two"]));
        assert_eq!(tail.read(), None);
        write("one\ntwo\nthree\nfour\n");
        assert_eq!(tail.read(), some(false, &["three", "four"]), "a half line waits for its end");
        write("another run, longer than the one before\n");
        assert_eq!(tail.read(), some(true, &["another run, longer than the one before"]));
        write("short\n");
        assert_eq!(tail.read(), some(true, &["short"]));
        fs::remove_dir_all(dir).unwrap();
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
