//! Windows: a console of the launcher's own that has no window, so the game opens none.
//!
//! Horizon's program is a windowed one, so `CREATE_NO_WINDOW` does nothing to it. It attaches to
//! its parent's console when there is one, and it starts the game, a console program, as from a
//! terminal. With no console anywhere above it, Windows gave the game a new one: a second window
//! that stayed while you played, and closing it closed the game. Now the program finds ours, and
//! the game gets the same one.

use std::{
    io::{BufRead, BufReader},
    path::PathBuf,
    process::{Command, Stdio},
};

#[link(name = "kernel32")]
extern "system" {
    fn AttachConsole(process_id: u32) -> i32;
}

/// Attaches this process to a console with no window, before it starts anything. Windows makes
/// such a console only for a program it starts: a helper gets one, we join it, the helper goes.
/// False (a console of our own already, or no helper) leaves things as they were.
pub fn attach() -> bool {
    // By its full path: nothing beside the launcher may stand in for it.
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let shell = PathBuf::from(root).join("System32").join("cmd.exe");
    let Ok(mut helper) = crate::quiet(&mut Command::new(shell))
        .args(["/d", "/c", "echo ready& pause"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    // Its first line says the console is there to join.
    let mut line = String::new();
    let mut out = helper.stdout.take().map(BufReader::new);
    let ready = out.as_mut().is_some_and(|o| o.read_line(&mut line).is_ok_and(|n| n > 0));
    // SAFETY: takes a process id; touches none of our memory.
    let attached = ready && unsafe { AttachConsole(helper.id()) } != 0;
    // The console stays while anyone is attached to it.
    let _ = helper.kill();
    let _ = helper.wait();
    attached
}

#[cfg(test)]
mod tests {
    use std::{
        process::{Command, Stdio},
        time::Duration,
    };

    #[link(name = "kernel32")]
    extern "system" {
        fn FreeConsole() -> i32;
        fn GetConsoleWindow() -> isize;
        fn GetConsoleProcessList(list: *mut u32, count: u32) -> u32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn IsWindowVisible(window: isize) -> i32;
    }

    #[test]
    fn a_program_started_without_flags_shares_a_console_no_one_sees() {
        // As the launcher starts: with none (the test runner has one).
        unsafe { FreeConsole() };
        assert!(super::attach(), "no console to join");
        let window = unsafe { GetConsoleWindow() };
        assert!(window == 0 || unsafe { IsWindowVisible(window) } == 0, "its window shows");
        // As Horizon's program starts the game: a console program, no flags of its own.
        let mut child = Command::new("cmd.exe")
            .args(["/d", "/c", "pause"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let shares = (0..500).any(|_| {
            let mut ids = [0u32; 64];
            let n = unsafe { GetConsoleProcessList(ids.as_mut_ptr(), 64) } as usize;
            std::thread::sleep(Duration::from_millis(10));
            ids[..n.min(64)].contains(&child.id())
        });
        let _ = child.kill();
        let _ = child.wait();
        assert!(shares, "it got a console of its own");
    }
}
