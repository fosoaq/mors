// Claim ESP, the game side: asks `/claims` and `/claims map` now and then, hides the answers, gives
// them to the module (core `claim_esp`) and keeps what it remembers in a file per server and account.
// Added as `game::mors_claims`.
use crate::game::Game;
use ::mors::core::modules::claim_book::Book;
use ::mors::core::modules::claim_esp as ce;
use ::mors::core::registry::NoticeKind;
use ::mors::core::runtime;
use std::cell::RefCell;
use std::path::PathBuf;

thread_local! {
    /// The file of the book in memory: the server and the account it is of.
    static FILE: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

fn file(game: &Game<'_>) -> Option<PathBuf> {
    let remote = game.remote.as_ref()?;
    let key: String = format!("{}-{}", remote.session.address, remote.session.name)
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || "._-".contains(c) { c } else { '_' })
        .collect();
    Some(game.native_data_dir(::mors::ID).join("claims").join(format!("{key}.txt")))
}

fn save(path: &std::path::Path, text: &str) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let partial = path.with_extension("partial");
    if std::fs::write(&partial, text).and_then(|()| std::fs::rename(&partial, path)).is_err() {
        log::warn!("Mors: claims not saved to {}", path.display());
    }
}

/// Once a tick.
pub(in crate::game) fn tick(game: &mut Game<'_>) {
    let (on, refresh) = runtime::with(|rt| (rt.registry.is_on(ce::ID), rt.registry.int(ce::ID, "refresh")));
    let file = if on { file(game) } else { None };
    // What was learnt is written as it comes; another server's or account's book is read in its place.
    let changed = runtime::with(|rt| {
        std::mem::take(&mut rt.modules.claim_esp.book.dirty).then(|| rt.modules.claim_esp.book.format())
    });
    let open = FILE.with_borrow_mut(|now| {
        if let (Some(path), Some(text)) = (now.as_deref(), changed) {
            save(path, &text);
        }
        (*now != file).then(|| {
            *now = file.clone();
            file.as_deref()
                .and_then(|p| std::fs::read_to_string(p).ok())
                .map_or_else(Book::default, |t| Book::parse(&t))
        })
    });
    if let Some(book) = open {
        runtime::with(|rt| rt.modules.claim_esp.open(book));
    }
    if file.is_none() {
        return;
    }
    let Some(p) = game.player.as_ref() else { return };
    let at = ((p.position.x.floor() as i32) >> 4, (p.position.z.floor() as i32) >> 4);
    let dim = game.dim.id().to_owned();
    let Some(ask) = runtime::with(|rt| rt.modules.claim_esp.due(&dim, at, refresh)) else { return };
    runtime::with(|rt| rt.set_passthrough(true));
    game.handle_chat_input(ask.command());
    runtime::with(|rt| rt.set_passthrough(false));
}

/// A system message from the server: true when it is a line of an answer, which then does not show.
pub(in crate::game) fn incoming(text: &str, key: Option<&str>) -> bool {
    if !runtime::with(|rt| rt.registry.is_on(ce::ID)) {
        return false;
    }
    let (hide, unknown) = runtime::with(|rt| {
        let s = &mut rt.modules.claim_esp;
        let unknown = s.unknown(text, key);
        (s.feed(text) || unknown, unknown)
    });
    if unknown {
        runtime::with(|rt| {
            if let Some(i) = rt.registry.index(ce::ID) {
                rt.registry.set_on(i, false);
            }
            rt.registry.notify(NoticeKind::Warn, "Claim ESP: this server has no /claims");
        });
    }
    hide
}
