//! Proxies (SOCKS5, SOCKS4a, HTTP CONNECT): how they are written, the handshakes and the check.
//! The list and the one in use are `share`'s. The game side hands over a server's address and
//! takes the socket.
//!
//! A proxy in use is never quietly dropped: what cannot be read or reached fails the connection,
//! because connecting directly would show the server the address the proxy was there to hide.

use std::{
    io::{Read, Write},
    net::{IpAddr, Ipv4Addr, TcpStream, ToSocketAddrs},
    time::{Duration, Instant},
};

use crate::share::Checked;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Socks5,
    Socks4,
    Http,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Socks5 => "SOCKS5",
            Kind::Socks4 => "SOCKS4",
            Kind::Http => "HTTP",
        }
    }
    fn scheme(self) -> &'static str {
        match self {
            Kind::Socks5 => "socks5",
            // 4a, as `connect` does: with plain socks4 a pack download would look the name up here.
            Kind::Socks4 => "socks4a",
            Kind::Http => "http",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proxy {
    pub kind: Kind,
    /// A name or an address, an IPv6 one without its brackets.
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
}

const FORMS: &str =
    "Write host:port, host:port:name:password or socks5://name:password@host:port (socks4://, http://).";

fn split_host_port(s: &str) -> Option<(&str, u16)> {
    let (host, port) = match s.strip_prefix('[') {
        Some(rest) => {
            let (host, after) = rest.split_once(']')?;
            (host, after.strip_prefix(':')?)
        }
        None => {
            let (host, port) = s.split_once(':')?;
            (host, port)
        }
    };
    let port: u16 = port.parse().ok()?;
    (!host.is_empty() && port != 0 && !host.contains(['/', '@'])).then_some((host, port))
}

impl Proxy {
    /// Reads the forms proxies are sold and shared in; without a scheme it is SOCKS5.
    pub fn parse(text: &str) -> Result<Proxy, String> {
        let text = text.trim();
        if text.is_empty() || text.contains(|c: char| c.is_whitespace() || c.is_control()) {
            return Err(FORMS.into());
        }
        let (kind, rest) = match text.split_once("://") {
            Some((scheme, rest)) => {
                let kind = match scheme.to_ascii_lowercase().as_str() {
                    "socks5" | "socks5h" | "socks" => Kind::Socks5,
                    "socks4" | "socks4a" => Kind::Socks4,
                    "http" => Kind::Http,
                    other => return Err(format!("No proxy type {other}: socks5, socks4 or http.")),
                };
                (kind, rest)
            }
            None => (Kind::Socks5, text),
        };
        // host:port:name:password, where a password may hold anything; else name:password@host:port.
        let parts: Vec<&str> = rest.splitn(4, ':').collect();
        let (address, user, password) = match parts[..] {
            [host, port, user, password]
                if !host.starts_with('[')
                    && !host.contains('@')
                    && !user.contains('@')
                    && port.parse::<u16>().is_ok() =>
            {
                (&rest[..host.len() + 1 + port.len()], user, password)
            }
            _ => match rest.rsplit_once('@') {
                Some((who, address)) => {
                    let (user, password) = who.split_once(':').unwrap_or((who, ""));
                    (address.trim_end_matches('/'), user, password)
                }
                None => (rest.trim_end_matches('/'), "", ""),
            },
        };
        let (host, port) = split_host_port(address).ok_or(FORMS)?;
        if user.len() > 255 || password.len() > 255 {
            return Err("A proxy's name and password are 255 characters at most.".into());
        }
        Ok(Proxy { kind, host: host.to_owned(), port, user: user.to_owned(), password: password.to_owned() })
    }

    /// `host:port`, without who signs in: what is shown.
    pub fn address(&self) -> String {
        if self.host.contains(':') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }

    pub fn url(&self) -> String {
        let who = if self.user.is_empty() && self.password.is_empty() {
            String::new()
        } else {
            format!("{}:{}@", self.user, self.password)
        };
        format!("{}://{who}{}", self.kind.scheme(), self.address())
    }

    /// A socket to `host:port` through this proxy. The name is resolved by the proxy.
    pub fn connect(&self, host: &str, port: u16, timeout: Duration) -> Result<TcpStream, String> {
        let fail = |why: String| format!("Proxy {}: {why}", self.address());
        // A name goes into a CONNECT line and a SOCKS request: nothing but a host's own characters.
        if !is_host_name(host) {
            return Err(fail("the server's name is not a valid host name".into()));
        }
        let mut stream = self.reach(timeout).map_err(fail)?;
        stream
            .set_read_timeout(Some(timeout))
            .and_then(|()| stream.set_write_timeout(Some(timeout)))
            .map_err(|e| fail(e.to_string()))?;
        match self.kind {
            Kind::Socks5 => self.socks5(&mut stream, host, port),
            Kind::Socks4 => self.socks4(&mut stream, host, port),
            Kind::Http => self.http(&mut stream, host, port),
        }
        .map_err(fail)?;
        stream.set_read_timeout(None).and_then(|()| stream.set_write_timeout(None)).map_err(|e| fail(e.to_string()))?;
        Ok(stream)
    }

    /// Where a Minecraft server address leads (`_minecraft._tcp.<host>` SRV on port 25565), asked
    /// over TCP through this proxy so this computer's DNS never sees the server's name. A proxy that
    /// forbids port 53 cannot be asked, and guessing port 25565 would reach another server on the
    /// same address: then the public resolvers are asked directly, which shows them the name and
    /// never shows the server anything. If the proxy itself cannot be reached or refuses the
    /// sign-in, returns `Err`; a name with no SRV record stays `(host, port)`.
    pub fn redirect(&self, host: &str, port: u16, timeout: Duration) -> Result<(String, u16), String> {
        self.redirect_at(host, port, "1.1.1.1", 53, &["1.1.1.1:53", "8.8.8.8:53"], timeout)
    }

    fn redirect_at(
        &self,
        host: &str,
        port: u16,
        dns_host: &str,
        dns_port: u16,
        direct: &[&str],
        timeout: Duration,
    ) -> Result<(String, u16), String> {
        let same = || (host.to_owned(), port);
        if port != 25565 || is_local(host) || host.trim_matches(['[', ']']).parse::<IpAddr>().is_ok() {
            return Ok(same());
        }
        let Some(ask) = srv_query(host) else { return Ok(same()) };
        let budget = timeout.min(Duration::from_secs(3));
        match self.connect(dns_host, dns_port, budget) {
            // Asked through the proxy: its answer stands, even a failing one (the proxy was
            // not bypassed, so nothing is asked of anyone else).
            Ok(mut s) => return Ok(srv_over(&mut s, &ask, budget).flatten().unwrap_or_else(same)),
            Err(e) if proxy_itself_failed(&e) => return Err(e),
            // Only a proxy that refused the connection to the resolver gets the fallback.
            Err(_) => {}
        }
        for resolver in direct {
            let Some(address) = resolver.to_socket_addrs().ok().and_then(|mut a| a.next()) else { continue };
            let Ok(mut s) = TcpStream::connect_timeout(&address, budget) else { continue };
            if let Some(found) = srv_over(&mut s, &ask, budget) {
                return Ok(found.unwrap_or_else(same));
            }
        }
        Ok(same())
    }

    fn reach(&self, timeout: Duration) -> Result<TcpStream, String> {
        let mut last = "the name has no address".to_string();
        for address in (self.host.as_str(), self.port).to_socket_addrs().map_err(|e| format!("unknown host: {e}"))? {
            match TcpStream::connect_timeout(&address, timeout) {
                Ok(stream) => return Ok(stream),
                Err(e) => last = format!("not reached: {e}"),
            }
        }
        Err(last)
    }

    /// RFC 1928, with RFC 1929's name and password when there are any.
    fn socks5(&self, s: &mut TcpStream, host: &str, port: u16) -> Result<(), String> {
        let signs = !self.user.is_empty() || !self.password.is_empty();
        send(s, if signs { &[5, 2, 0, 2] } else { &[5, 1, 0] })?;
        match read::<2>(s)? {
            [5, 0] => {}
            [5, 2] if signs => {
                let mut hello = vec![1, self.user.len() as u8];
                hello.extend_from_slice(self.user.as_bytes());
                hello.push(self.password.len() as u8);
                hello.extend_from_slice(self.password.as_bytes());
                send(s, &hello)?;
                if read::<2>(s)?[1] != 0 {
                    return Err("the name or password was refused".into());
                }
            }
            [5, _] => return Err("it wants a sign-in it was not given".into()),
            _ => return Err("not a SOCKS5 proxy".into()),
        }
        let mut ask = vec![5, 1, 0];
        match host.parse::<IpAddr>() {
            Ok(IpAddr::V4(ip)) => {
                ask.push(1);
                ask.extend_from_slice(&ip.octets());
            }
            Ok(IpAddr::V6(ip)) => {
                ask.push(4);
                ask.extend_from_slice(&ip.octets());
            }
            Err(_) => {
                let len = u8::try_from(host.len()).map_err(|_| "the server's name is too long")?;
                ask.extend([3, len]);
                ask.extend_from_slice(host.as_bytes());
            }
        }
        ask.extend_from_slice(&port.to_be_bytes());
        send(s, &ask)?;
        let [version, reply, _, kind] = read::<4>(s)?;
        if version != 5 {
            return Err("not a SOCKS5 proxy".into());
        }
        if reply != 0 {
            let why = match reply {
                2 => "its rules forbid that server",
                3 => "the server's network is unreachable",
                4 => "the server's host is unreachable",
                5 => "the server refused the connection",
                6 => "the connection timed out",
                _ => "it could not connect to the server",
            };
            return Err(why.into());
        }
        // The address it bound, which nothing here needs, is still to be read off the stream.
        let rest = match kind {
            1 => 4 + 2,
            4 => 16 + 2,
            3 => usize::from(read::<1>(s)?[0]) + 2,
            _ => return Err("an answer it should not give".into()),
        };
        s.read_exact(&mut vec![0; rest]).map_err(|e| e.to_string())
    }

    /// SOCKS4, and 4a's way of sending a name.
    fn socks4(&self, s: &mut TcpStream, host: &str, port: u16) -> Result<(), String> {
        let ip = host.parse::<Ipv4Addr>().ok();
        let mut ask = vec![4, 1];
        ask.extend_from_slice(&port.to_be_bytes());
        ask.extend_from_slice(&ip.map_or([0, 0, 0, 1], |ip| ip.octets()));
        ask.extend_from_slice(self.user.as_bytes());
        ask.push(0);
        if ip.is_none() {
            ask.extend_from_slice(host.as_bytes());
            ask.push(0);
        }
        send(s, &ask)?;
        match read::<8>(s)? {
            [0, 0x5a, ..] => Ok(()),
            [0, ..] => Err("it refused the connection".into()),
            _ => Err("not a SOCKS4 proxy".into()),
        }
    }

    fn http(&self, s: &mut TcpStream, host: &str, port: u16) -> Result<(), String> {
        let target = if host.contains(':') { format!("[{host}]:{port}") } else { format!("{host}:{port}") };
        let mut ask = format!("CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n");
        if !self.user.is_empty() || !self.password.is_empty() {
            let who = base64(format!("{}:{}", self.user, self.password).as_bytes());
            ask.push_str(&format!("Proxy-Authorization: Basic {who}\r\n"));
        }
        ask.push_str("\r\n");
        send(s, ask.as_bytes())?;
        // A byte at a time: what follows the answer belongs to the server.
        let mut answer = Vec::new();
        while !answer.ends_with(b"\r\n\r\n") {
            if answer.len() >= 8192 {
                return Err("its answer is too long".into());
            }
            answer.push(read::<1>(s)?[0]);
        }
        let status = String::from_utf8_lossy(&answer);
        let line = status.lines().next().unwrap_or_default();
        match line.split_whitespace().nth(1) {
            Some("200") if line.starts_with("HTTP/") => Ok(()),
            Some("407") => Err("the name or password was refused".into()),
            Some(code) if line.starts_with("HTTP/") => Err(format!("it answered {code} to CONNECT")),
            _ => Err("not an HTTP proxy".into()),
        }
    }
}

fn send(s: &mut TcpStream, data: &[u8]) -> Result<(), String> {
    s.write_all(data).map_err(|e| e.to_string())
}

fn read<const N: usize>(s: &mut TcpStream) -> Result<[u8; N], String> {
    let mut out = [0; N];
    s.read_exact(&mut out).map_err(|e| match e.kind() {
        std::io::ErrorKind::UnexpectedEof => "it closed the connection".to_string(),
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut => "it did not answer".to_string(),
        _ => e.to_string(),
    })?;
    Ok(out)
}

fn base64(data: &[u8]) -> String {
    const CHARS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let mut b = [0; 3];
        b[..chunk.len()].copy_from_slice(chunk);
        let n = u32::from_be_bytes([0, b[0], b[1], b[2]]);
        for i in 0..4 {
            out.push(if i <= chunk.len() { CHARS[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

fn proxy_itself_failed(err: &str) -> bool {
    [
        "unknown host:",
        "not reached:",
        "the name has no address",
        "the name or password was refused",
        "it wants a sign-in it was not given",
        "not a SOCKS5 proxy",
        "not a SOCKS4 proxy",
        "not an HTTP proxy",
    ]
    .iter()
    .any(|needle| err.contains(needle))
}

fn srv_query(host: &str) -> Option<Vec<u8>> {
    let clean = host.trim_end_matches('.');
    if clean.is_empty() {
        return None;
    }
    let mut msg = vec![0x4d, 0x53, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
    for label in ["_minecraft", "_tcp"].into_iter().chain(clean.split('.')) {
        if label.is_empty() || label.len() > 63 {
            return None;
        }
        msg.push(label.len() as u8);
        msg.extend_from_slice(label.as_bytes());
    }
    msg.extend_from_slice(&[0x00, 0x00, 0x21, 0x00, 0x01]);
    let len = u16::try_from(msg.len()).ok()?;
    let mut framed = Vec::with_capacity(2 + msg.len());
    framed.extend_from_slice(&len.to_be_bytes());
    framed.extend_from_slice(&msg);
    Some(framed)
}

fn dns_name(buf: &[u8], mut pos: usize) -> Option<(String, usize)> {
    let mut labels = Vec::new();
    let mut after = None;
    for _ in 0..64 {
        let &b = buf.get(pos)?;
        if b == 0 {
            return Some((labels.join("."), after.unwrap_or(pos + 1)));
        }
        if b & 0xc0 == 0xc0 {
            let &lo = buf.get(pos + 1)?;
            after.get_or_insert(pos + 2);
            pos = (usize::from(b & 0x3f) << 8) | usize::from(lo);
            continue;
        }
        if b & 0xc0 != 0 {
            return None;
        }
        let len = usize::from(b);
        let slice = buf.get(pos + 1..pos + 1 + len)?;
        labels.push(std::str::from_utf8(slice).ok()?);
        pos += 1 + len;
    }
    None
}

/// A host name or an address as written in a CONNECT line: letters, digits, `-`, `_`, `.`, and
/// `:` with brackets for IPv6; at most 253 characters.
fn is_host_name(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':' | '[' | ']'))
}

/// One SRV question over a TCP stream: `None` if it was not answered, `Some(None)` if the name
/// has no SRV record, else where the record leads.
fn srv_over(s: &mut TcpStream, ask: &[u8], budget: Duration) -> Option<Option<(String, u16)>> {
    s.set_write_timeout(Some(budget)).ok()?;
    s.set_read_timeout(Some(budget)).ok()?;
    send(s, ask).ok()?;
    let len = usize::from(u16::from_be_bytes(read::<2>(s).ok()?));
    if !(12..=4096).contains(&len) {
        return None;
    }
    let mut buf = vec![0; len];
    s.read_exact(&mut buf).ok()?;
    srv_answer(&buf)
}

fn srv_answer(buf: &[u8]) -> Option<Option<(String, u16)>> {
    // NOERROR and NXDOMAIN are answers; anything else (SERVFAIL, REFUSED) is not.
    if buf.len() < 12 || buf[0..2] != [0x4d, 0x53] || buf[2] & 0x80 == 0 || !matches!(buf[3] & 0x0f, 0 | 3) {
        return None;
    }
    let qd = u16::from_be_bytes([buf[4], buf[5]]);
    let an = u16::from_be_bytes([buf[6], buf[7]]);
    let mut pos = 12;
    for _ in 0..qd {
        pos = dns_name(buf, pos)?.1.checked_add(4)?;
        if pos > buf.len() {
            return None;
        }
    }
    let mut best: Option<(u16, u16, String, u16)> = None;
    for _ in 0..an {
        pos = dns_name(buf, pos)?.1;
        let head = buf.get(pos..pos + 10)?;
        let rtype = u16::from_be_bytes([head[0], head[1]]);
        let rclass = u16::from_be_bytes([head[2], head[3]]);
        let rdlen = usize::from(u16::from_be_bytes([head[8], head[9]]));
        pos += 10;
        let rdata = buf.get(pos..pos + rdlen)?;
        if rtype == 33 && rclass == 1 && rdlen >= 7 {
            let prio = u16::from_be_bytes([rdata[0], rdata[1]]);
            let weight = u16::from_be_bytes([rdata[2], rdata[3]]);
            let port = u16::from_be_bytes([rdata[4], rdata[5]]);
            if let Some((target, _)) = dns_name(buf, pos + 6) {
                if is_host_name(&target)
                    && port != 0
                    && best.as_ref().is_none_or(|b| (prio, std::cmp::Reverse(weight)) < (b.0, std::cmp::Reverse(b.1)))
                {
                    best = Some((prio, weight, target, port));
                }
            }
        }
        pos += rdlen;
    }
    Some(best.map(|(_, _, host, port)| (host, port)))
}

/// This machine or its own network: reached directly, a proxy could not get there.
pub fn is_local(host: &str) -> bool {
    let host = host.trim_matches(['[', ']']).trim_end_matches('.').to_ascii_lowercase();
    let v4 = |ip: Ipv4Addr| ip.is_loopback() || ip.is_private() || ip.is_link_local() || ip.is_unspecified();
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => v4(ip),
        Ok(IpAddr::V6(ip)) => {
            ip.is_loopback()
                || ip.is_unspecified()
                || ip.is_unique_local()
                || ip.is_unicast_link_local()
                || ip.to_ipv4_mapped().is_some_and(v4)
        }
        Err(_) => host == "localhost" || host.ends_with(".localhost") || host.ends_with(".local"),
    }
}

/// Every proxy in a pasted text, one a line or several with blanks, commas or semicolons between,
/// and the pieces that are none. A line that starts with `#` is skipped.
pub fn parse_many(text: &str) -> (Vec<Proxy>, Vec<String>) {
    let (mut found, mut bad) = (Vec::new(), Vec::new());
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        // Whole first: a password may have a comma in it.
        let parts: Vec<&str> =
            if Proxy::parse(line).is_ok() && line.matches("://").count() < 2 && !line.contains([',', ';']) {
                vec![line]
            } else {
                let apart: Vec<&str> =
                    line.split(|c: char| c.is_whitespace() || c == ',' || c == ';').filter(|p| !p.is_empty()).collect();
                if apart.iter().all(|p| Proxy::parse(p).is_ok()) || Proxy::parse(line).is_err() {
                    apart
                } else {
                    vec![line]
                }
            };
        for part in parts {
            match Proxy::parse(part) {
                Ok(p) if !found.contains(&p) => found.push(p),
                Ok(_) => {}
                Err(_) => bad.push(part.to_owned()),
            }
        }
    }
    (found, bad)
}

/// Whether a proxy works: a small page read through it, the time to it, and the country it goes
/// out in. Never connects there directly.
pub fn check(proxy: &Proxy, timeout: Duration) -> (Checked, Option<String>) {
    // By its number: plain SOCKS4 knows no names. The address answers `/cdn-cgi/trace` only for a
    // Cloudflare name in Host (for its own number it answers 301).
    check_at(proxy, "1.1.1.1", 80, timeout)
}

fn check_at(proxy: &Proxy, host: &str, port: u16, timeout: Duration) -> (Checked, Option<String>) {
    let ask = || -> Result<(u32, String), String> {
        let started = Instant::now();
        let mut s = proxy.connect(host, port, timeout)?;
        let left = || timeout.checked_sub(started.elapsed()).filter(|t| !t.is_zero()).ok_or("too slow");
        s.set_write_timeout(Some(left()?)).map_err(|e| e.to_string())?;
        send(
            &mut s,
            format!("GET /cdn-cgi/trace HTTP/1.0\r\nHost: cloudflare.com\r\nConnection: close\r\n\r\n").as_bytes(),
        )?;
        let (mut page, mut ms, mut some) = (Vec::new(), None, [0; 1024]);
        loop {
            s.set_read_timeout(Some(left()?)).map_err(|e| e.to_string())?;
            let n = s.read(&mut some).map_err(|e| e.to_string())?;
            ms.get_or_insert_with(|| started.elapsed().as_millis() as u32);
            page.extend_from_slice(&some[..n]);
            if n == 0 || page.len() > 16 * 1024 {
                return Ok((ms.unwrap_or_default().max(1), String::from_utf8_lossy(&page).into_owned()));
            }
            // Some proxies keep the line open after the page.
            if page.windows(4).any(|w| w == b"loc=") && page.ends_with(b"\n") {
                return Ok((ms.unwrap_or_default().max(1), String::from_utf8_lossy(&page).into_owned()));
            }
        }
    };
    match ask() {
        // A page of the proxy's own ("pay first") is no answer.
        Ok((ms, page))
            if page
                .lines()
                .next()
                .is_some_and(|l| l.starts_with("HTTP/") && l.split_whitespace().nth(1) == Some("200"))
                && page.contains("loc=") =>
        {
            let code = page.lines().find_map(|l| l.trim().strip_prefix("loc="));
            (Checked::Answers { ms }, code.and_then(country))
        }
        _ => (Checked::NoAnswer, None),
    }
}

/// A country by its two letters; the letters where the table has no name.
fn country(code: &str) -> Option<String> {
    // XX: not known; T1: the Tor network.
    if code.len() != 2 || !code.bytes().all(|b| b.is_ascii_uppercase()) || code == "XX" {
        return None;
    }
    let at = COUNTRIES.split('|').find_map(|c| c.strip_prefix(code)?.strip_prefix(' '));
    Some(at.unwrap_or(code).to_owned())
}

const COUNTRIES: &str = "AE United Arab Emirates|AL Albania|AM Armenia|AR Argentina|AT Austria|AU Australia|AZ Azerbaijan|\
BA Bosnia and Herzegovina|BD Bangladesh|BE Belgium|BG Bulgaria|BH Bahrain|BO Bolivia|BR Brazil|BY Belarus|CA Canada|\
CH Switzerland|CL Chile|CN China|CO Colombia|CR Costa Rica|CY Cyprus|CZ Czechia|DE Germany|DK Denmark|DO Dominican Republic|\
DZ Algeria|EC Ecuador|EE Estonia|EG Egypt|ES Spain|FI Finland|FR France|GB United Kingdom|GE Georgia|GR Greece|GT Guatemala|\
HK Hong Kong|HN Honduras|HR Croatia|HU Hungary|ID Indonesia|IE Ireland|IL Israel|IN India|IQ Iraq|IR Iran|IS Iceland|IT Italy|\
JO Jordan|JP Japan|KE Kenya|KG Kyrgyzstan|KH Cambodia|KR South Korea|KW Kuwait|KZ Kazakhstan|LA Laos|LB Lebanon|LK Sri Lanka|\
LT Lithuania|LU Luxembourg|LV Latvia|MA Morocco|MC Monaco|MD Moldova|ME Montenegro|MK North Macedonia|MM Myanmar|MN Mongolia|\
MO Macao|MT Malta|MX Mexico|MY Malaysia|NG Nigeria|NL Netherlands|NO Norway|NP Nepal|NZ New Zealand|OM Oman|PA Panama|PE Peru|\
PH Philippines|PK Pakistan|PL Poland|PR Puerto Rico|PS Palestine|PT Portugal|PY Paraguay|QA Qatar|RO Romania|RS Serbia|\
RU Russia|SA Saudi Arabia|SC Seychelles|SE Sweden|SG Singapore|SI Slovenia|SK Slovakia|SV El Salvador|SY Syria|TH Thailand|\
TJ Tajikistan|TM Turkmenistan|TN Tunisia|TR Turkey|TW Taiwan|UA Ukraine|US United States|UY Uruguay|UZ Uzbekistan|\
VE Venezuela|VN Vietnam|ZA South Africa";

/// The list as versions before 0.18 kept it: one a line, the one in use marked with `*`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct List {
    pub proxies: Vec<Proxy>,
    pub current: Option<usize>,
}

impl List {
    pub fn parse(text: &str) -> List {
        let mut list = List::default();
        for line in text.lines() {
            let (used, line) = match line.trim().strip_prefix('*') {
                Some(rest) => (true, rest),
                None => (false, line),
            };
            if let Ok(proxy) = Proxy::parse(line) {
                if used && list.current.is_none() {
                    list.current = Some(list.proxies.len());
                }
                list.proxies.push(proxy);
            }
        }
        list
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn proxy(kind: Kind, host: &str, port: u16, user: &str, password: &str) -> Proxy {
        Proxy { kind, host: host.into(), port, user: user.into(), password: password.into() }
    }

    #[test]
    fn the_forms_proxies_come_in() {
        assert_eq!(Proxy::parse("1.2.3.4:1080"), Ok(proxy(Kind::Socks5, "1.2.3.4", 1080, "", "")));
        assert_eq!(Proxy::parse("p.example:80:bob:s3:c@t"), Ok(proxy(Kind::Socks5, "p.example", 80, "bob", "s3:c@t")));
        assert_eq!(
            Proxy::parse("http://bob:p@ss@p.example:8080/"),
            Ok(proxy(Kind::Http, "p.example", 8080, "bob", "p@ss"))
        );
        assert_eq!(Proxy::parse("SOCKS4://[2001:db8::1]:9"), Ok(proxy(Kind::Socks4, "2001:db8::1", 9, "", "")));
        for bad in ["", "p.example", "p.example:0", "p.example:x", "https://p.example:1", "a b:1", "::1:1080"] {
            assert!(Proxy::parse(bad).is_err(), "{bad}");
        }
        for text in ["socks5://bob:p@ss@[::1]:1080", "http://1.2.3.4:3128", "socks4://me:@h:1"] {
            let p = Proxy::parse(text).unwrap();
            assert_eq!(Proxy::parse(&p.url()), Ok(p));
        }
    }

    #[test]
    fn local_addresses_are_not_proxied() {
        for local in ["localhost", "127.0.0.1", "192.168.1.5", "10.0.0.2", "[::1]", "nas.local", "::ffff:127.0.0.1"] {
            assert!(is_local(local), "{local}");
        }
        for away in ["play.example.com", "8.8.8.8", "2001:4860::1"] {
            assert!(!is_local(away), "{away}");
        }
    }

    /// A proxy that expects `asks` in turn and gives each its `answers`, then says `hi` as the server.
    fn fake(script: Vec<(Vec<u8>, Vec<u8>)>) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            for (ask, answer) in script {
                let mut got = vec![0; ask.len()];
                s.read_exact(&mut got).unwrap();
                assert_eq!(got, ask);
                s.write_all(&answer).unwrap();
            }
            let _ = s.write_all(b"hi");
        });
        port
    }

    fn through(kind: Kind, port: u16, user: &str, password: &str) -> Result<String, String> {
        let p = proxy(kind, "127.0.0.1", port, user, password);
        let mut stream = p.connect("mc.example", 25565, Duration::from_secs(5))?;
        let mut said = [0; 2];
        stream.read_exact(&mut said).map_err(|e| e.to_string())?;
        Ok(String::from_utf8_lossy(&said).into_owned())
    }

    fn bytes(parts: &[&[u8]]) -> Vec<u8> {
        parts.concat()
    }

    #[test]
    fn socks5_signs_in_and_sends_the_name() {
        let port = fake(vec![
            (vec![5, 2, 0, 2], vec![5, 2]),
            (bytes(&[&[1, 3], b"bob", &[2], b"pw"]), vec![1, 0]),
            (bytes(&[&[5, 1, 0, 3, 10], b"mc.example", &[0x63, 0xdd]]), vec![5, 0, 0, 1, 0, 0, 0, 0, 0, 0]),
        ]);
        assert_eq!(through(Kind::Socks5, port, "bob", "pw"), Ok("hi".into()));
    }

    #[test]
    fn socks5_says_why_it_failed() {
        let port = fake(vec![
            (vec![5, 1, 0], vec![5, 0]),
            (bytes(&[&[5, 1, 0, 3, 10], b"mc.example", &[0x63, 0xdd]]), vec![5, 5, 0, 1, 0, 0, 0, 0, 0, 0]),
        ]);
        assert!(through(Kind::Socks5, port, "", "").unwrap_err().ends_with("the server refused the connection"));
    }

    #[test]
    fn socks4a_sends_the_name() {
        let ask = bytes(&[&[4, 1, 0x63, 0xdd, 0, 0, 0, 1], b"bob", &[0], b"mc.example", &[0]]);
        let port = fake(vec![(ask, vec![0, 0x5a, 0, 0, 0, 0, 0, 0])]);
        assert_eq!(through(Kind::Socks4, port, "bob", ""), Ok("hi".into()));
    }

    #[test]
    fn http_connects_and_takes_no_byte_of_the_server() {
        let ask = b"CONNECT mc.example:25565 HTTP/1.1\r\nHost: mc.example:25565\r\nProxy-Authorization: Basic Ym9iOnB3\r\n\r\n";
        let port = fake(vec![(ask.to_vec(), b"HTTP/1.1 200 Connection established\r\n\r\n".to_vec())]);
        assert_eq!(through(Kind::Http, port, "bob", "pw"), Ok("hi".into()));
        let ask = b"CONNECT mc.example:25565 HTTP/1.1\r\nHost: mc.example:25565\r\n\r\n";
        let port = fake(vec![(ask.to_vec(), b"HTTP/1.1 407 Proxy Authentication Required\r\n\r\n".to_vec())]);
        assert!(through(Kind::Http, port, "", "").unwrap_err().ends_with("refused"));
    }

    #[test]
    fn a_pasted_text_gives_every_proxy_in_it() {
        let (found, bad) =
            parse_many("# mine\n1.1.1.1:1, http://2.2.2.2:2 ; nonsense\n\n3.3.3.3:3:bob:p,w\r\n1.1.1.1:1\n");
        assert_eq!(found.iter().map(Proxy::address).collect::<Vec<_>>(), ["1.1.1.1:1", "2.2.2.2:2", "3.3.3.3:3"]);
        assert_eq!(found[2].password, "p,w");
        assert_eq!(bad, ["nonsense"]);
    }

    fn page(answer: &[u8]) -> Proxy {
        let ask = b"CONNECT 1.1.1.1:80 HTTP/1.1\r\nHost: 1.1.1.1:80\r\n\r\n".to_vec();
        let get = b"GET /cdn-cgi/trace HTTP/1.0\r\nHost: cloudflare.com\r\nConnection: close\r\n\r\n".to_vec();
        let port = fake(vec![(ask, b"HTTP/1.1 200 OK\r\n\r\n".to_vec()), (get, answer.to_vec())]);
        proxy(Kind::Http, "127.0.0.1", port, "", "")
    }

    #[test]
    fn a_check_finds_the_country_and_only_a_real_answer_counts() {
        let soon = Duration::from_secs(5);
        let (checked, country) = check(&page(b"HTTP/1.1 200 OK\r\n\r\nfl=1\nloc=NL\ntls=off\n"), soon);
        assert!(matches!(checked, Checked::Answers { ms } if ms > 0));
        assert_eq!(country.as_deref(), Some("Netherlands"));
        assert_eq!(check(&page(b"HTTP/1.1 200 OK\r\n\r\nloc=ZZ\n"), soon).1.as_deref(), Some("ZZ"));
        for bad in [&b"HTTP/1.1 403 No\r\n\r\nloc=NL\n"[..], b"HTTP/1.1 200 OK\r\n\r\nPay first\n"] {
            assert_eq!(check(&page(bad), soon), (Checked::NoAnswer, None));
        }
        let gone = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        assert_eq!(check(&proxy(Kind::Socks5, "127.0.0.1", gone, "", ""), soon), (Checked::NoAnswer, None));
    }

    #[test]
    fn a_name_that_is_not_a_host_never_reaches_a_handshake() {
        let p = proxy(Kind::Http, "127.0.0.1", 9, "", "");
        for bad in ["a\r\nHost: x", "a b", "", "a/b", "x\0"] {
            assert!(
                p.connect(bad, 25565, Duration::from_millis(100)).unwrap_err().contains("not a valid host name"),
                "{bad:?}"
            );
        }
        assert!(!is_host_name(&"a".repeat(254)) && is_host_name("play.example.org") && is_host_name("[::1]"));
    }

    #[test]
    fn a_proxy_that_drips_is_given_up_in_time() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\n\r\n");
            while s.write_all(b"x").is_ok() {
                std::thread::sleep(Duration::from_millis(20));
            }
        });
        let started = Instant::now();
        assert_eq!(
            check(&proxy(Kind::Http, "127.0.0.1", port, "", ""), Duration::from_millis(300)).0,
            Checked::NoAnswer
        );
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn srv_redirect_asks_dns_over_tcp_through_the_proxy() {
        let ask_connect = b"CONNECT 1.1.1.1:53 HTTP/1.1\r\nHost: 1.1.1.1:53\r\n\r\n".to_vec();
        let ask_dns = srv_query("play.example.org").unwrap();
        let mut msg = vec![0x4d, 0x53, 0x81, 0x80, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00];
        msg.extend_from_slice(&ask_dns[2 + 12..]);
        let rdata = b"\x00\x0a\x00\x05\x63\xe2\x04node\x07example\x03org\x00";
        msg.extend_from_slice(&[0xc0, 0x0c, 0x00, 0x21, 0x00, 0x01, 0x00, 0x00, 0x00, 0x3c]);
        msg.extend_from_slice(&(rdata.len() as u16).to_be_bytes());
        msg.extend_from_slice(rdata);
        let mut framed = (msg.len() as u16).to_be_bytes().to_vec();
        framed.extend_from_slice(&msg);
        let port = fake(vec![(ask_connect, b"HTTP/1.1 200 OK\r\n\r\n".to_vec()), (ask_dns, framed)]);
        let p = proxy(Kind::Http, "127.0.0.1", port, "", "");
        assert_eq!(
            p.redirect_at("play.example.org", 25565, "1.1.1.1", 53, &[], Duration::from_secs(3)).unwrap(),
            ("node.example.org".into(), 25570)
        );
        // Non-default ports and local addresses skip SRV completely.
        assert_eq!(
            p.redirect("play.example.org", 25566, Duration::from_secs(1)).unwrap(),
            ("play.example.org".into(), 25566)
        );
        assert_eq!(p.redirect("127.0.0.1", 25565, Duration::from_secs(1)).unwrap(), ("127.0.0.1".into(), 25565));
        // A proxy that blocks port 53 and no resolver to fall back on keeps the original address.
        let blocked = fake(vec![(
            b"CONNECT 1.1.1.1:53 HTTP/1.1\r\nHost: 1.1.1.1:53\r\n\r\n".to_vec(),
            b"HTTP/1.1 403 Forbidden\r\n\r\n".to_vec(),
        )]);
        let p2 = proxy(Kind::Http, "127.0.0.1", blocked, "", "");
        assert_eq!(
            p2.redirect_at("play.example.org", 25565, "1.1.1.1", 53, &[], Duration::from_secs(3)).unwrap(),
            ("play.example.org".into(), 25565)
        );
        // A dead proxy fails immediately.
        let dead = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        assert!(
            proxy(Kind::Socks5, "127.0.0.1", dead, "", "")
                .redirect("play.example.org", 25565, Duration::from_secs(1))
                .is_err()
        );
    }
}
