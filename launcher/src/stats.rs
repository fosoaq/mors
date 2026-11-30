//! How many play: Horizon as a whole (its telemetry's live count) and the official Horizon SMP (the
//! server's own status answer, as the game's Multiplayer list asks it).

use serde::Deserialize;
use std::{
    io::{Read, Write},
    net::{TcpStream, ToSocketAddrs},
    time::Duration,
};

/// Horizon's telemetry service: `GET /v1/live` answers how many games sent "I'm playing" lately.
pub const TELEMETRY: &str = "https://telemetry.playhorizon.dev";
/// The official Horizon SMP's status address (its SRV record's port, so no lookup is needed).
pub const OFFICIAL_SMP: (&str, u16) = ("play.playhorizon.dev", 24454);
/// The address players type for the official Horizon SMP.
pub const OFFICIAL_SMP_ADDRESS: &str = "play.playhorizon.dev";

#[derive(Deserialize)]
struct Live {
    playing: u64,
}

/// How many play Horizon right now, if the service answers.
pub fn playing_now() -> Option<u64> {
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(5)).build();
    let live: Live = agent
        .get(&format!("{TELEMETRY}/v1/live"))
        .set("User-Agent", "mors-launcher")
        .call()
        .ok()?
        .into_json()
        .ok()?;
    Some(live.playing)
}

/// Players online and the most a server takes, by its status answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Players {
    pub online: u64,
    pub max: u64,
}

/// A server's players by the status request every Minecraft client sends for its server list.
pub fn server_players(host: &str, port: u16, timeout: Duration) -> Option<Players> {
    let addr = (host, port).to_socket_addrs().ok()?.next()?;
    let mut stream = TcpStream::connect_timeout(&addr, timeout).ok()?;
    stream.set_read_timeout(Some(timeout)).ok()?;
    stream.set_write_timeout(Some(timeout)).ok()?;
    stream.write_all(&handshake(host, port)).ok()?;
    stream.write_all(&[1, 0]).ok()?;
    let len = read_varint(&mut stream)? as usize;
    if len > 1 << 20 {
        return None;
    }
    let mut body = vec![0u8; len];
    stream.read_exact(&mut body).ok()?;
    let mut cursor = &body[..];
    if read_varint(&mut cursor)? != 0 {
        return None;
    }
    let text_len = read_varint(&mut cursor)? as usize;
    let text = std::str::from_utf8(cursor.get(..text_len)?).ok()?;
    players_of(text)
}

/// The official Horizon SMP's players online.
pub fn official_smp() -> Option<u64> {
    server_players(OFFICIAL_SMP.0, OFFICIAL_SMP.1, Duration::from_secs(3)).map(|p| p.online)
}

fn players_of(status_json: &str) -> Option<Players> {
    #[derive(Deserialize)]
    struct Status {
        players: P,
    }
    #[derive(Deserialize)]
    struct P {
        online: u64,
        max: u64,
    }
    let s: Status = serde_json::from_str(status_json).ok()?;
    Some(Players { online: s.players.online, max: s.players.max })
}

/// The handshake that asks for the status (next state 1), framed with its length.
fn handshake(host: &str, port: u16) -> Vec<u8> {
    let mut body = Vec::new();
    write_varint(&mut body, 0); // packet id
    write_varint(&mut body, -1i32 as u32); // any protocol: only the status is wanted
    write_varint(&mut body, host.len() as u32);
    body.extend_from_slice(host.as_bytes());
    body.extend_from_slice(&port.to_be_bytes());
    write_varint(&mut body, 1);
    let mut framed = Vec::new();
    write_varint(&mut framed, body.len() as u32);
    framed.extend(body);
    framed
}

fn write_varint(out: &mut Vec<u8>, mut v: u32) {
    loop {
        if v & !0x7f == 0 {
            out.push(v as u8);
            return;
        }
        out.push((v as u8 & 0x7f) | 0x80);
        v >>= 7;
    }
}

fn read_varint(r: &mut impl Read) -> Option<u32> {
    let mut value = 0u32;
    for i in 0..5 {
        let mut b = [0u8];
        r.read_exact(&mut b).ok()?;
        value |= ((b[0] & 0x7f) as u32) << (7 * i);
        if b[0] & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

/// `1284` → `1 284`, as the launcher writes counts.
pub fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('\u{202f}');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varints_round_trip_like_the_protocol() {
        for v in [0u32, 1, 127, 128, 255, 25565, 2097151, u32::MAX] {
            let mut out = Vec::new();
            write_varint(&mut out, v);
            assert_eq!(read_varint(&mut &out[..]), Some(v));
        }
        let mut out = Vec::new();
        write_varint(&mut out, 300);
        assert_eq!(out, [0xac, 0x02]);
    }

    #[test]
    fn the_status_answer_gives_the_players() {
        let json = r#"{"version":{"name":"26.3","protocol":777},"players":{"max":500,"online":143},"description":"x"}"#;
        assert_eq!(players_of(json), Some(Players { online: 143, max: 500 }));
        assert_eq!(players_of("{}"), None);
    }

    #[test]
    fn counts_get_thin_spaces() {
        assert_eq!(thousands(7), "7");
        assert_eq!(thousands(1284), "1\u{202f}284");
        assert_eq!(thousands(1234567), "1\u{202f}234\u{202f}567");
    }
}
