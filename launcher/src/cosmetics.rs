//! Horizon's cosmetics service (the Wardrobe and the Shop), as Horizon's own launcher talks to it.
//! Ported from Horizon's `launcher/src/wardrobe.rs` (horizon-rust/horizon, LGPL-3.0-or-later).
//!
//! The service learns who the player is the way an online-mode server does: it hands out a one-time
//! server id, the launcher tells Mojang's session server that the account joins it, and the service
//! asks Mojang. The Minecraft token comes from Horizon's program (`account session`), is used for
//! that one request to Mojang and is never kept; the service gives back a session of its own.

use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

pub const API: &str = "https://cosmetics.playhorizon.dev";
/// Where cosmetics are bought (Paddle checkout on Horizon's website).
pub const SHOP_URL: &str = "https://playhorizon.dev/shop";
const SESSION_SERVER: &str = "https://sessionserver.mojang.com";

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Claim {
    #[serde(default)]
    pub items: Vec<String>,
    #[serde(default)]
    pub claimed: Option<bool>,
    #[serde(default)]
    pub open: bool,
    #[serde(default)]
    pub one_click: bool,
}

impl Claim {
    /// The founder set can be claimed here, in one click.
    pub fn here(&self) -> bool {
        self.open && self.one_click && self.claimed == Some(false)
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Entry {
    pub id: String,
    #[serde(default)]
    pub slot: String,
    #[serde(default)]
    pub names: BTreeMap<String, String>,
    #[serde(default)]
    pub lines: BTreeMap<String, String>,
    /// Price per currency, in cents.
    #[serde(default)]
    pub prices: BTreeMap<String, u32>,
    #[serde(default)]
    pub collection: Option<String>,
}

fn words<'a>(w: &'a BTreeMap<String, String>, lang: &str) -> Option<&'a str> {
    w.get(lang).or_else(|| w.get("en_us")).map(String::as_str)
}

impl Entry {
    pub fn name(&self, lang: &str) -> &str {
        words(&self.names, lang).unwrap_or(&self.id)
    }

    pub fn line(&self, lang: &str) -> Option<&str> {
        words(&self.lines, lang)
    }

    /// The price as the shop shows it (`4.99 USD`), the first currency listed.
    pub fn price(&self) -> Option<String> {
        let (cur, cents) = self.prices.iter().next()?;
        Some(format!("{}.{:02} {}", cents / 100, cents % 100, cur.to_uppercase()))
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Catalogue {
    #[serde(default)]
    pub items: Vec<Entry>,
    #[serde(default)]
    pub claim: Claim,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Me {
    pub uuid: String,
    pub name: String,
    #[serde(default)]
    pub owned: Vec<String>,
    /// Slot → item id.
    #[serde(default)]
    pub equipped: BTreeMap<String, String>,
    #[serde(default = "yes")]
    pub visible: bool,
    #[serde(default)]
    pub claim: Claim,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug)]
pub struct Session {
    pub token: String,
    pub until: Instant,
}

impl Session {
    pub fn live(&self) -> bool {
        Instant::now() < self.until
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(15))
        .user_agent(&format!("mors-launcher/{}", env!("CARGO_PKG_VERSION")))
        .build()
}

/// Why a request failed, in plain words.
fn refusal(status: u16, code: &str) -> String {
    match (status, code) {
        (401, _) => "The Wardrobe session ended. Open the Wardrobe again.".into(),
        (403, "not_owned") | (400, "wrong_slot") | (404, "item") => "That item isn't in your Wardrobe.".into(),
        (_, "sales_off" | "claim_closed" | "claim_not_open" | "not_for_sale") => {
            "The shop isn't selling right now. Nothing was charged.".into()
        }
        _ => format!("Horizon's cosmetics service answered {status}. Try again later."),
    }
}

fn call(method: &str, path: &str, session: Option<&Session>, body: Option<Value>) -> Result<Value, String> {
    let url = format!("{API}{path}");
    let mut request = agent().request(method, &url).set("Accept", "application/json");
    if let Some(s) = session {
        if !s.live() {
            return Err(refusal(401, ""));
        }
        request = request.set("Authorization", &format!("Bearer {}", s.token));
    }
    let result = match body {
        Some(b) => request.send_json(b),
        None => request.call(),
    };
    match result {
        Ok(r) => r.into_json().map_err(|_| refusal(200, "")),
        Err(ureq::Error::Status(status, r)) => {
            let v: Value = r.into_json().unwrap_or(Value::Null);
            Err(refusal(status, v["error"].as_str().unwrap_or("")))
        }
        Err(ureq::Error::Transport(_)) => {
            Err("Could not reach Horizon's cosmetics service. Check your internet connection.".into())
        }
    }
}

fn parse<T: for<'de> Deserialize<'de>>(v: Value) -> Result<T, String> {
    serde_json::from_value(v).map_err(|e| format!("The cosmetics service's answer did not read: {e}"))
}

pub fn catalogue() -> Result<Catalogue, String> {
    parse(call("GET", "/v1/catalogue", None, None)?)
}

/// Signs `name` in with the account's Minecraft token (`uuid` without dashes is what Mojang takes).
pub fn sign_in(name: &str, uuid: &str, access_token: &str) -> Result<Session, String> {
    #[derive(Deserialize)]
    struct Start {
        server_id: String,
    }
    #[derive(Deserialize)]
    struct Finish {
        session: String,
        expires_in: u64,
    }
    let start: Start = parse(call("POST", "/v1/auth/start", None, Some(json!({})))?)?;
    let profile: String = uuid.chars().filter(|c| *c != '-').collect();
    let joined = agent()
        .post(&format!("{SESSION_SERVER}/session/minecraft/join"))
        .send_json(json!({ "accessToken": access_token, "selectedProfile": profile, "serverId": start.server_id }));
    match joined {
        Ok(_) => {}
        Err(ureq::Error::Status(403, _)) => return Err("Mojang could not confirm your account. Sign in again and retry.".into()),
        Err(_) => return Err("Mojang's session server is not answering. Try again later.".into()),
    }
    let finish: Finish = parse(call("POST", "/v1/auth/finish", None, Some(json!({ "server_id": start.server_id, "name": name })))?)?;
    Ok(Session { token: finish.session, until: Instant::now() + Duration::from_secs(finish.expires_in.saturating_sub(60)) })
}

pub fn me(s: &Session) -> Result<Me, String> {
    parse(call("GET", "/v1/me", Some(s), None)?)
}

/// Wears `item` in `slot`, or takes the slot's item off (`None`).
pub fn equip(s: &Session, slot: &str, item: Option<&str>) -> Result<Me, String> {
    parse(call("PUT", "/v1/equipped", Some(s), Some(json!({ "slot": slot, "item": item })))?)
}

pub fn set_visible(s: &Session, visible: bool) -> Result<Me, String> {
    parse(call("PUT", "/v1/visible", Some(s), Some(json!({ "visible": visible })))?)
}

/// Claims the founder set here (only where `Claim::here`).
pub fn claim(s: &Session) -> Result<Me, String> {
    match call("POST", "/v1/claim", Some(s), Some(json!({}))) {
        Err(e) if e.contains("409") => me(s),
        other => parse(other?),
    }
}

/// The front of a skin as a flat figure (head, body, arms, legs with their outer layers), 16×32
/// pixels scaled ×8 without smoothing, as PNG bytes.
pub fn figure(skin_png: &[u8]) -> Result<Vec<u8>, String> {
    let skin = image::load_from_memory_with_format(skin_png, image::ImageFormat::Png).map_err(|e| e.to_string())?.to_rgba8();
    let tall = skin.height() >= 64;
    let mut out = image::RgbaImage::new(16, 32);
    // (source x, y, width, height, target x, y); the second layer drawn over the first.
    let mut parts: Vec<(u32, u32, u32, u32, u32, u32)> = vec![
        (8, 8, 8, 8, 4, 0),
        (20, 20, 8, 12, 4, 8),
        (44, 20, 4, 12, 0, 8),
        (4, 20, 4, 12, 4, 20),
    ];
    parts.push(if tall { (36, 52, 4, 12, 12, 8) } else { (44, 20, 4, 12, 12, 8) });
    parts.push(if tall { (20, 52, 4, 12, 8, 20) } else { (4, 20, 4, 12, 8, 20) });
    parts.push((40, 8, 8, 8, 4, 0));
    if tall {
        parts.extend([(20, 36, 8, 12, 4, 8), (44, 36, 4, 12, 0, 8), (52, 52, 4, 12, 12, 8), (4, 36, 4, 12, 4, 20), (4, 52, 4, 12, 8, 20)]);
    }
    for (sx, sy, w, h, tx, ty) in parts {
        for y in 0..h {
            for x in 0..w {
                if sx + x >= skin.width() || sy + y >= skin.height() {
                    continue;
                }
                let p = *skin.get_pixel(sx + x, sy + y);
                if p[3] > 0 {
                    out.put_pixel(tx + x, ty + y, p);
                }
            }
        }
    }
    let big = image::imageops::resize(&out, 128, 256, image::imageops::FilterType::Nearest);
    let mut bytes = Vec::new();
    big.write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prices_read_in_cents() {
        let mut e = Entry::default();
        e.prices.insert("usd".into(), 499);
        assert_eq!(e.price().as_deref(), Some("4.99 USD"));
    }

    #[test]
    fn the_founder_claim_needs_all_three() {
        let c = Claim { open: true, one_click: true, claimed: Some(false), ..Default::default() };
        assert!(c.here());
        assert!(!Claim { claimed: Some(true), ..c.clone() }.here());
    }

    #[test]
    fn a_me_answer_reads() {
        let me: Me = serde_json::from_str(
            r#"{"uuid":"u","name":"n","owned":["cape"],"equipped":{"back":"cape"},"claim":{"items":[],"open":false}}"#,
        )
        .unwrap();
        assert!(me.visible);
        assert_eq!(me.equipped.get("back").map(String::as_str), Some("cape"));
    }
}
