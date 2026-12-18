//! Book Bot: writes the book and quills in your hotbar full, one after another (random or file
//! text, pages, characters, delay, sign with a title and its count). The file is `book.txt` in
//! Mors' data folder.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "book_bot";

pub fn info() -> Info {
    Info::new(ID, "Book Bot", Category::Player, "Writes your book and quills full of text.")
        .setting(
            Setting::choice("mode", "Mode", &["random", "ascii", "file"], "random")
                .help("Random characters, random ASCII, or book.txt from Mors' folder."),
        )
        .setting(Setting::int("pages", "Pages", 50, 1, 100))
        .setting(Setting::int("characters", "Characters a page", 128, 1, 1024).shown_when("mode", &["random", "ascii"]))
        .setting(Setting::int("delay", "Delay", 20, 1, 200).unit(" ticks"))
        .setting(Setting::bool("sign", "Sign", true))
        .setting(Setting::text("title", "Title", "Mors").shown_when("sign", &["on"]))
        .setting(Setting::bool("count", "Number the titles", true).shown_when("sign", &["on"]))
}

/// A small, seeded generator (splitmix64).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

/// Random pages: `ascii` printable ASCII, else any character from the Basic Multilingual Plane
/// a book can show (no surrogates, no controls).
pub fn random_pages(seed: u64, pages: usize, chars: usize, ascii: bool) -> Vec<String> {
    let mut rng = Rng(seed);
    (0..pages)
        .map(|_| {
            (0..chars)
                .map(|_| {
                    if ascii {
                        char::from(0x21 + (rng.next() % 94) as u8)
                    } else {
                        loop {
                            let c = 0x800 + (rng.next() % (0xD7FF - 0x800)) as u32;
                            if let Some(c) = char::from_u32(c) {
                                break c;
                            }
                        }
                    }
                })
                .collect()
        })
        .collect()
}

/// A text cut into pages of at most 256 characters (what a page shows), at most `pages`.
pub fn text_pages(text: &str, pages: usize) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    chars.chunks(256).take(pages).map(|c| c.iter().collect()).filter(|p: &String| !p.is_empty()).collect()
}

/// The title of the `n`th book (from 1).
pub fn title(base: &str, count: bool, n: u32) -> String {
    let t = if count { format!("{base} #{n}") } else { base.to_string() };
    t.chars().take(32).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages() {
        let p = random_pages(7, 3, 10, true);
        assert_eq!(p.len(), 3);
        assert!(p.iter().all(|s| s.chars().count() == 10 && s.is_ascii()));
        assert_ne!(random_pages(7, 1, 10, false), random_pages(8, 1, 10, false));
        assert_eq!(text_pages(&"a".repeat(600), 100).len(), 3);
        assert_eq!(title("Mors", true, 3), "Mors #3");
    }
}
