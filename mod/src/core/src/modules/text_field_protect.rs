//! Text Field Protect: a text box that holds a password shows stars for it: the line starts with one of the
//! listed words (`/login`, `/register`, `/email`), the word stays and what follows turns to stars. What is
//! sent is untouched.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "text_field_protect";

pub fn info() -> Info {
    Info::new(
        ID,
        "Text Field Protect",
        Category::Client,
        "Hides a password typed after /login or /register in the chat box.",
    )
    .safe()
    .setting(Setting::list(
        "words",
        "Words",
        &["/login", "/l", "/register", "/reg", "/email", "/changepassword", "/cp"],
    ))
}

/// What a text box shows for `value`: the same text, or, when it starts with one of `words` and has more
/// after it, the word, a space and a star for every other character (so the cursor still lines up).
pub fn shown(value: &str, words: &[String]) -> Option<String> {
    let first_end = value.find(char::is_whitespace)?;
    let word = &value[..first_end];
    if !words.iter().any(|w| w.eq_ignore_ascii_case(word)) {
        return None;
    }
    let mut out = String::with_capacity(value.len());
    out.push_str(word);
    out.extend(value[first_end..].chars().map(|c| if c.is_whitespace() { c } else { '*' }));
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words() -> Vec<String> {
        ["/login", "/register"].map(String::from).to_vec()
    }

    #[test]
    fn what_follows_the_word_turns_to_stars_and_keeps_its_length() {
        let v = "/login hunter2 hunter2";
        let s = shown(v, &words()).unwrap();
        assert_eq!(s, "/login ******* *******");
        assert_eq!(s.chars().count(), v.chars().count());
        assert_eq!(shown("/LOGIN abc", &words()).unwrap(), "/LOGIN ***");
    }

    #[test]
    fn other_lines_and_a_bare_word_are_shown_as_typed() {
        assert_eq!(shown("/login", &words()), None);
        assert_eq!(shown("/home base", &words()), None);
        assert_eq!(shown("hello /login x", &words()), None);
    }
}
