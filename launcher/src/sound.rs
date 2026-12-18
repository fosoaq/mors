//! The launcher's one sound: an update is ready (`Settings::update_sound`). Played by what each
//! system already has, so the launcher carries no audio library; a system without it stays silent.

const UPDATE: &[u8] = include_bytes!("../assets/sounds/update.wav");

#[cfg(windows)]
pub fn update_ready(_home: &crate::home::Home) {
    #[link(name = "winmm")]
    extern "system" {
        fn PlaySoundW(sound: *const core::ffi::c_void, module: *mut core::ffi::c_void, flags: u32) -> i32;
    }
    const SND_ASYNC: u32 = 0x1;
    const SND_NODEFAULT: u32 = 0x2;
    const SND_MEMORY: u32 = 0x4;
    // The system's own volume for notifications ("System Sounds" in the mixer).
    const SND_SYSTEM: u32 = 0x0020_0000;
    // SAFETY: `UPDATE` is a whole WAV file that lives as long as the program, as SND_MEMORY with SND_ASYNC asks.
    unsafe {
        PlaySoundW(UPDATE.as_ptr().cast(), std::ptr::null_mut(), SND_ASYNC | SND_NODEFAULT | SND_MEMORY | SND_SYSTEM);
    }
}

#[cfg(not(windows))]
pub fn update_ready(home: &crate::home::Home) {
    let file = home.root.join("update.wav");
    std::thread::spawn(move || {
        if std::fs::metadata(&file).map(|m| m.len()).ok() != Some(UPDATE.len() as u64)
            && std::fs::write(&file, UPDATE).is_err()
        {
            return;
        }
        let players: &[&str] = if cfg!(target_os = "macos") { &["afplay"] } else { &["pw-play", "paplay", "aplay"] };
        for player in players {
            let played = std::process::Command::new(player)
                .arg(&file)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
            if played.is_ok_and(|s| s.success()) {
                break;
            }
        }
    });
}
