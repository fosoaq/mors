//! The launcher's steps without its window: look, install, and everything Play does before it
//! starts the game. For checking a release on a machine someone is using.
//!
//!   MORS_LAUNCHER_HOME=DIR MORS_GITHUB_TOKEN=… mors-check [look|check|install|download-update|apply-update|ready|build|signin]...

use mors_launcher::{
    flow::{self, Event},
    home::Home,
};

fn main() {
    if let Some(code) = mors_launcher::rustc_wrapper() {
        std::process::exit(code);
    }
    let home = Home::locate();
    let steps: Vec<String> = std::env::args().skip(1).collect();
    let steps = if steps.is_empty() { vec!["look".into(), "check".into(), "install".into(), "ready".into()] } else { steps };
    for name in steps {
        let step: fn(&Home, &flow::Tx) = match name.as_str() {
            "look" => flow::look,
            "check" => flow::check,
            "install" => flow::install,
            "download-update" => flow::download_update,
            "apply-update" => flow::apply_update,
            "ready" => flow::get_ready,
            "build" => flow::build_mods,
            "signin" => flow::sign_in,
            other => {
                eprintln!("unknown step {other}");
                std::process::exit(2);
            }
        };
        println!("== {name}");
        let (tx, rx) = async_channel::unbounded();
        let h = home.clone();
        let worker = std::thread::spawn(move || step(&h, &tx));
        let mut failed = false;
        while let Ok(event) = rx.recv_blocking() {
            match event {
                Event::Progress(what, done, total) if done != total && done % (32 << 20) >= (1 << 20) => {
                    let _ = what;
                }
                Event::Done(Err(e)) => {
                    println!("FAILED: {e}");
                    failed = true;
                }
                Event::Done(Ok(())) => println!("ok"),
                other => println!("{other:?}"),
            }
        }
        let _ = worker.join();
        if failed {
            std::process::exit(1);
        }
    }
}
