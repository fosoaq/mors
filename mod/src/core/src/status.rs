//! Who plays and through what, in the server list's top left corner: "Logged in as <name>", and the
//! proxy in use or "No proxy". A click on either opens its window.

use crate::kit::{self, Align, Argb, Ctx, Draw, Ui, medium};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    /// The name servers will see; none while no account was chosen.
    pub name: Option<String>,
    /// Where the proxy in use goes out (its country, else its address); none: directly.
    pub proxy: Option<String>,
    /// Its last measured answer.
    pub ms: Option<u32>,
    /// Why the chosen proxy can't be used: connections fail until that is put right.
    pub broken: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Accounts,
    Proxies,
}

#[derive(Debug, Default)]
pub struct State {
    hits: Vec<(kit::Rect, Choice)>,
}

const X: f32 = 18.0;
const Y: f32 = 16.0;
const H: f32 = 36.0;

impl State {
    pub fn frame(&mut self, cx: &Ctx<'_>, f: &Facts) -> Vec<Draw> {
        let mut ui = Ui::new(cx);
        let who: Vec<(&str, Argb)> = match &f.name {
            Some(n) => vec![("Logged in as ", kit::DIM), (n, kit::INK)],
            None => vec![("No account", kit::WARN)],
        };
        row(&mut ui, Y, who, Choice::Accounts, |ui, at| match &f.name {
            Some(n) => ui.draws.push(Draw::Head { who: n.clone(), at, size: 22.0 }),
            None => ui.icon("user", at, 22.0, kit::DIM),
        });
        let ms = f.ms.map(|ms| format!(", {ms} ms")).unwrap_or_default();
        let via: Vec<(&str, Argb)> = match &f.proxy {
            _ if f.broken => vec![("The proxy can't be used", kit::BAD)],
            Some(p) => vec![("Proxy ", kit::DIM), (p, kit::INK), (&ms, kit::DIM)],
            None => vec![("No proxy", kit::DIM)],
        };
        row(&mut ui, Y + H + 2.0, via, Choice::Proxies, |ui, at| ui.icon("network", at, 22.0, kit::DIM));
        self.hits = ui.hits;
        ui.draws
    }

    pub fn press(&self, at: [f32; 2]) -> Option<Choice> {
        kit::at(&self.hits, at).map(|(_, c)| c)
    }
}

fn row<'a>(
    ui: &mut Ui<'a, Choice>,
    y: f32,
    words: Vec<(&str, Argb)>,
    choice: Choice,
    picture: impl FnOnce(&mut Ui<'a, Choice>, [f32; 2]),
) {
    let font = medium(17);
    let w: f32 = words.iter().map(|(t, _)| ui.width(t, font)).sum();
    let r = [X, y, w + 52.0, H];
    if ui.hover(r) {
        ui.rect(r, 9.0, 0xE626_262C);
    }
    picture(ui, [X + 8.0, y + 7.0]);
    let mut x = X + 40.0;
    for (text, color) in words {
        x += ui.line([x, y, w + 1.0, H], text, font, color, Align::Left);
    }
    ui.hit(r, choice);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::tests::ctx;

    fn said(d: &[Draw]) -> String {
        d.iter()
            .filter_map(|d| if let Draw::Type { text, .. } = d { Some(text.as_str()) } else { None })
            .collect::<Vec<_>>()
            .join("|")
    }

    #[test]
    fn says_who_and_through_what_and_opens_both() {
        let mut s = State::default();
        let f = Facts { name: Some("Notch".into()), proxy: Some("Germany".into()), ms: Some(38), broken: false };
        assert_eq!(said(&s.frame(&ctx([0.0, 0.0]), &f)), "Logged in as |Notch|Proxy |Germany|, 38 ms");
        assert_eq!(s.press([40.0, 30.0]), Some(Choice::Accounts));
        assert_eq!(s.press([40.0, 70.0]), Some(Choice::Proxies));
        assert_eq!(s.press([900.0, 30.0]), None);
        assert_eq!(said(&s.frame(&ctx([0.0, 0.0]), &Facts::default())), "No account|No proxy");
        let broken = Facts { broken: true, ..f };
        assert!(
            said(&s.frame(&ctx([0.0, 0.0]), &broken)).ends_with("The proxy can't be used"),
            "never looks like a direct connection"
        );
    }
}
